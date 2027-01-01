//! Decides how much of this the graphics card can take.
//!
//! Cards come in thousands, and the work depends on the size of the window as much as on the card. So
//! rather than keep a list, draw a screen full of letters a few times and hold a stopwatch.
//! Whatever the user picked themselves is never touched.
use crate::gpu::{Gpu, QUALITY};
use crate::meta::alike;
use crate::Core;
use web_time::{Duration, Instant};

pub const GAMER: usize = 1;
/// Milliseconds a frame may take for the levels above GAMER. Leaves some of a 60th of a second
/// for everything else, like getting the frame to a terminal.
const AMPLE: f32 = 12.0;
/// What is still better than giving up on ray tracing.
const TOLERABLE: f32 = 25.0;
/// Frames per second that make us wonder, if it goes on for PATIENCE seconds.
const SLOW: f32 = 25.0;
const PATIENCE: f32 = 5.0;
/// Seconds to leave things alone after wondering. Doubles each time, as it may not be the card's fault.
const REST: f32 = 60.0;
/// Seconds a window has to keep its size before it counts.
const SETTLED: f32 = 1.0;

/// The best level up to `most` that is fast enough, given a way to time them in milliseconds.
fn choose(most: usize, mut time: impl FnMut(usize) -> f32) -> usize {
    let mut ms = time(GAMER);
    if ms > TOLERABLE {
        // Not a given: POTATO draws more pixels, and some cards mind that more than the rays. When in
        // doubt it is the safer one, as its cost depends less on what is on the screen.
        return if time(0) < ms * 1.15 { 0 } else { GAMER };
    }
    let mut best = GAMER;
    while ms <= AMPLE && best < most {
        ms = time(best + 1);
        if ms <= AMPLE {
            best += 1;
        }
    }
    best
}

/// Milliseconds per frame, at its best. Cards need a moment to wake up, so give them one.
fn time(mut frame: impl FnMut()) -> f32 {
    frame(); // sets things up, which should not count
    let (start, mut best) = (Instant::now(), f32::MAX);
    for n in 1..=60 {
        let t = Instant::now();
        frame();
        best = best.min(t.elapsed().as_secs_f32() * 1000.0);
        // Hopeless is clear after two.
        if n >= 2 && best > TOLERABLE * 4.0 || n >= 3 && start.elapsed() > Duration::from_millis(100) {
            break;
        }
    }
    best
}

/// Times this card on a screen of this size. Takes about half a second.
pub fn measure(core: &mut Core, gpu: &mut Gpu, w: u32, h: u32, most: usize) -> usize {
    let view = gpu.scratch(w, h);
    let inst = core.sim.rehearsal(&mut core.lib);
    let g = core.sim.globals(w, h);
    choose(most, |q| {
        time(|| {
            gpu.render(0, Some(&view), w, h, q, &core.lib, &inst, &[], g);
            gpu.device.poll(wgpu::Maintain::Wait);
        })
    })
}

/// Keeps an eye on the frame rate.
#[derive(Default)]
pub struct Judge {
    /// The size the current level was chosen for.
    size: Option<(u32, u32)>,
    /// The size last seen, and for how many seconds.
    seen: (u32, u32),
    still: f32,
    /// Seconds spent at an embarrassing frame rate, and until we may wonder again.
    slow: f32,
    rest: f32,
    wondered: i32,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Fine,
    /// No level has been chosen for this size.
    Resized,
    Slow,
}

impl Judge {
    fn look(&mut self, size: (u32, u32), dt: f32, fps: f32) -> Verdict {
        // One long pause is a laptop that was closed, not a slow card.
        let dt = dt.min(0.5);
        self.still = if size == self.seen { self.still + dt } else { 0.0 };
        self.seen = size;
        self.rest = (self.rest - dt).max(0.0);
        self.slow = if fps < SLOW && self.rest == 0.0 { self.slow + dt } else { 0.0 };
        match self.size {
            Some(s) if !alike(s, size) && self.still < SETTLED => Verdict::Fine,
            Some(s) if alike(s, size) => {
                if self.slow < PATIENCE {
                    return Verdict::Fine;
                }
                (self.slow, self.rest) = (0.0, REST * 2f32.powi(self.wondered));
                self.wondered += 1;
                Verdict::Slow
            }
            _ => {
                (self.size, self.slow) = (Some(size), 0.0);
                Verdict::Resized
            }
        }
    }
}

/// Call once per frame, after the tick. Returns true if it took a while, so that the time is not
/// held against the next frame.
pub fn review(core: &mut Core, gpu: &mut Gpu, (w, h): (u32, u32), dt: f32, fps: f32) -> bool {
    if core.picked {
        return false;
    }
    let first = core.judge.size.is_none();
    let before = core.quality;
    let measured = match core.judge.look((w, h), dt, fps) {
        Verdict::Fine => return false,
        Verdict::Resized => match core.sim.meta.judged(&gpu.info.name, (w, h)) {
            Some(q) => {
                core.quality = q;
                false
            }
            None => {
                core.quality = measure(core, gpu, w, h, QUALITY.len() - 1);
                core.sim.meta.judge(&gpu.info.name, (w, h), core.quality);
                if first {
                    core.sim.meta.toasts.push_back(format!("YOUR GPU HAS BEEN ASSESSED: {}", QUALITY[core.quality].name));
                }
                true
            }
        },
        // The card may be hot, busy, or on battery. Or it is not the card at all, and a lower level would
        // not help. Not written down, as it may have a better day tomorrow.
        Verdict::Slow if before == 0 => false,
        Verdict::Slow => {
            core.quality = measure(core, gpu, w, h, before);
            true
        }
    };
    if core.quality != before && !first {
        core.sim.popup(QUALITY[core.quality].name, [1.0, 0.7, 0.1]);
    }
    measured
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(ms: [f32; 5]) -> (usize, Vec<usize>) {
        let mut tried = vec![];
        let q = choose(4, |q| {
            tried.push(q);
            ms[q]
        });
        (q, tried)
    }

    #[test]
    fn the_best_level_that_is_fast_enough_wins() {
        assert_eq!(pick([1.0, 1.0, 2.0, 6.0, 11.0]), (4, vec![1, 2, 3, 4]));
        // Levels beyond the first slow one are never tried: they could take seconds.
        assert_eq!(pick([3.0, 4.0, 30.0, 300.0, 3000.0]), (1, vec![1, 2]));
        // No room to go up, but good enough to stay.
        assert_eq!(pick([9.0, 20.0, 90.0, 900.0, 9000.0]), (1, vec![1]));
        assert_eq!(pick([20.0, 40.0, 400.0, 4000.0, 9999.0]), (0, vec![1, 0]));
        assert_eq!(pick([41.0, 40.0, 400.0, 4000.0, 9999.0]), (0, vec![1, 0]), "about the same");
        // POTATO is slower on some cards, and then it is no use.
        assert_eq!(pick([50.0, 40.0, 400.0, 4000.0, 9999.0]), (1, vec![1, 0]));
    }

    fn watch(j: &mut Judge, size: (u32, u32), secs: f32, fps: f32) -> Vec<Verdict> {
        let n = (secs * 20.0) as usize;
        (0..n).map(|_| j.look(size, 0.05, fps)).filter(|v| *v != Verdict::Fine).collect()
    }

    #[test]
    fn sizes_are_judged_once_they_settle() {
        let (small, big) = ((1280, 760), (1920, 1080));
        let mut j = Judge::default();
        assert_eq!(watch(&mut j, small, 3.0, 60.0), [Verdict::Resized], "once at the start");
        assert_eq!(watch(&mut j, (1290, 770), 3.0, 60.0), [], "barely a change");
        // Dragging the edge of the window.
        for i in 0..40 {
            assert_eq!(j.look((1400 + i * 10, 1000), 0.05, 60.0), Verdict::Fine);
        }
        assert_eq!(watch(&mut j, big, 0.9, 60.0), []);
        assert_eq!(watch(&mut j, big, 3.0, 60.0), [Verdict::Resized]);
    }

    #[test]
    fn slowness_has_to_last() {
        let size = (1280, 760);
        let mut j = Judge::default();
        watch(&mut j, size, 1.0, 60.0);
        assert_eq!(watch(&mut j, size, 4.0, 10.0), []);
        assert_eq!(watch(&mut j, size, 1.0, 60.0), []);
        assert_eq!(j.look(size, 3600.0, 10.0), Verdict::Fine, "a closed laptop is not slow");
        assert_eq!(watch(&mut j, size, 30.0, 10.0), [Verdict::Slow], "and then it rests");
        assert_eq!(watch(&mut j, size, 50.0, 10.0), [Verdict::Slow]);
    }
}

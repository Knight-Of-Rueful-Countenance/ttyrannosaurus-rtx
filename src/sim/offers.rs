//! Urgency. One countdown, shared by everything that is about to end and never does.
use super::guide::tile;
use super::*;
use crate::meta::PACK_COST;

/// Shows as 04:59 and falls.
const COUNTDOWN: f32 = 299.99;
/// How long the banner admits that the event did not end.
const EXTENDED: f32 = 5.0;
/// Seconds after launch before the starter pack drops in. It waits for a gap in the typing.
const OFFER_AFTER: f32 = 2.5;
const OFFER_LULL: f32 = 1.5;

/// (command, XP multiplier). One a day. The bonus is real, and about ten XP.
const EVENTS: [(&str, u64); 9] = [
    ("git commit", 2),
    ("ls", 2),
    ("cd ..", 3),
    ("exit", 2),
    ("man", 5),
    ("git blame", 3),
    ("ping", 2),
    ("emacs", 10),
    ("git status", 2),
];
const CONTENTS: [&str; 4] = ["1 x FOSSIL PULL", "500 x AMBER (YOUR OWN)", "1 x GRAVEL, ASSORTED", "A SENSE OF PRIDE AND ACCOMPLISHMENT"];

pub(super) struct Offers {
    left: f32,
    /// Times the countdown has run out this session.
    loops: u32,
    /// Seconds until the starter pack appears, or None once it has.
    pack_in: Option<f32>,
}

impl Offers {
    pub(super) fn new(meta: &Meta) -> Self {
        // People still in the tutorial get one peaceful launch.
        Offers { left: COUNTDOWN, loops: 0, pack_in: (meta.tutorial == DONE).then_some(OFFER_AFTER) }
    }

    fn clock(&self) -> String {
        format!("{:02}:{:02}", self.left as u32 / 60, self.left as u32 % 60)
    }

    fn just_extended(&self) -> bool {
        self.loops > 0 && self.left > COUNTDOWN - EXTENDED
    }
}

impl Sim {
    fn event(&self) -> (&'static str, u64) {
        EVENTS[self.meta.day().rem_euclid(EVENTS.len() as i64) as usize]
    }

    pub(super) fn step_offers(&mut self, dt: f32) {
        self.offers.left -= dt;
        if self.offers.left <= 0.0 {
            self.offers.left = COUNTDOWN;
            self.offers.loops += 1;
        }
        // Even the starter pack knows not to talk over a legendary.
        let show = self.reveal.is_some() || self.popup.is_some() || self.hole > 0.0 || self.disco > 0.0;
        let busy = self.calm || self.alt || self.panel_open() || show || self.idle < OFFER_LULL;
        if let Some(t) = &mut self.offers.pack_in {
            *t -= dt;
            if *t < 0.0 && !busy {
                self.offers.pack_in = None;
                self.toggle(Panel::Pack);
            }
        }
    }

    /// Pay out if this command is the one on offer. `cmd` is trimmed and lower case.
    pub(super) fn event_command(&mut self, cmd: &str) {
        let (what, times) = self.event();
        if runs(cmd, what) && !self.calm {
            let bonus = crate::meta::COMMAND_XP * (times - 1);
            self.meta.gain(bonus);
            let at = self.banner_at().unwrap_or(self.cookie_pos()) + vec3(0.0, 0.9, 0.6);
            self.floaters.push((format!("+{bonus} XP"), at, 0.0));
        }
    }

    pub(super) fn claim_pack(&mut self, audio: &Audio) {
        match self.meta.buy_pack() {
            Sale::TooPoor(days) => self.too_poor(days, audio),
            _ => {
                let n = self.meta.packs;
                self.meta.toasts.push_back(match n {
                    1 => "CONGRATULATIONS ON STARTING".into(),
                    _ => format!("YOU HAVE NOW STARTED {n} TIMES"),
                });
                audio.play(Sfx::Stab, 1.0);
                self.pull(audio);
            }
        }
    }

    pub(super) fn click_pack(&mut self, button: bool, audio: &Audio) {
        let (w, h) = self.panel_half();
        let m = self.mouse_at(PANEL_Z);
        // Tested first, because it was put as close to the button as legally possible.
        if (m.y - self.decline_y(h)).abs() < 0.35 && m.x.abs() < w * 0.9 {
            self.close_panels();
            self.meta.toasts.push_back("NOTED. SEE YOU NEXT LAUNCH.".into());
        } else if button {
            self.claim_pack(audio);
        }
    }

    fn decline_y(&self, h: f32) -> f32 {
        -h + 0.28
    }

    /// Middle of the gap between the status line and the buttons, if there is one worth using.
    fn banner_at(&self) -> Option<Vec3> {
        let half = self.cols as f32 * self.cw / 2.0;
        let (left, right) = (-half + self.hud_width(), half - self.bar_width());
        (right - left > BANNER + 0.8).then(|| vec3((left + right) / 2.0, self.cookie_pos().y, 0.0))
    }

    pub(super) fn draw_event(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        // The combo counter needs the same spot.
        let hide = self.calm || self.alt || self.combo >= COMBO_SHOWS || self.meta.tutorial != DONE;
        let Some(at) = self.banner_at().filter(|_| !hide) else { return };
        let (what, times) = self.event();
        let word = match times {
            2 => "DOUBLE".into(),
            3 => "TRIPLE".into(),
            n => format!("{n}x"),
        };
        let (line, col) = if self.offers.just_extended() {
            ("EXTENDED! LUCKY YOU".into(), [0.1, 1.0, 0.35])
        } else {
            // The last ten seconds are very exciting.
            let hot = self.offers.left < 10.0 && (self.time * 6.0).sin() > 0.0;
            (format!("ENDS IN {}", self.offers.clock()), if hot { FIRE } else { [0.75, 0.85, 1.0] })
        };
        self.fitted(out, lib, &format!("{word} XP ON {what}!"), at + Vec3::Y * 0.33, 0.62, BANNER, [1.0, 0.6, 0.1], 0.7);
        self.fitted(out, lib, &line, at - Vec3::Y * 0.33, 0.55, BANNER, col, 0.6);
    }

    pub(super) fn draw_pack(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        let (w, h) = self.panel_half();
        let (white, gold, dim) = ([0.75, 0.85, 1.0], [1.0, 0.6, 0.1], [0.35, 0.4, 0.55]);
        let hue = [0.0, 2.1, 4.2].map(|p: f32| 0.55 + 0.45 * (self.time * 4.0 + p).cos());
        let pulse = self.pulse();
        self.fitted(out, lib, "STARTER PACK", vec3(0.0, h * 0.84, PANEL_Z + 0.2), 1.6, w * 1.5, gold, 0.6);
        self.fitted(out, lib, "99% OFF!", vec3(0.0, h * 0.54, PANEL_Z + 0.4), 2.8 * pulse, w * 1.5, hue, 0.8);
        // Same width for both halves, so the line through the old price stays on it.
        let size = 0.95f32.min(w * 1.7 / (30.0 * self.cw));
        let was = vec3(-7.5 * self.cw * size, h * 0.25, PANEL_Z);
        self.text(out, lib, "WAS 80,000", was, size, Quat::IDENTITY, dim, 0.6, 4.0);
        let line = 6.4 * self.cw * size;
        out[CUBE as usize].push(tile(was + vec3(2.0 * self.cw * size, 0.0, 0.3), [line, 0.12, 0.1], [1.0, 0.08, 0.05], 0.9));
        self.text(out, lib, &format!("NOW {PACK_COST} AMBER"), was + Vec3::X * 15.0 * self.cw * size, size, Quat::IDENTITY, white, 0.7, 4.0);
        for (i, c) in CONTENTS.iter().enumerate() {
            self.fitted(out, lib, c, vec3(0.0, h * (0.08 - 0.12 * i as f32), PANEL_Z), (h * 0.09).min(0.8), w * 1.7, white, 0.45);
        }
        let ends = if self.offers.just_extended() { "OFFER EXTENDED. LUCKY YOU.".into() } else { format!("OFFER ENDS IN {}", self.offers.clock()) };
        self.fitted(out, lib, &ends, vec3(0.0, -h * 0.46, PANEL_Z), (h * 0.11).min(0.9), w * 1.7, FIRE, 0.9);
        self.button(out, lib, if self.meta.packs == 0 { "CLAIM NOW" } else { "START AGAIN" });
        self.fitted(out, lib, "NO THANKS, I ENJOY PAYING FULL PRICE", vec3(0.0, self.decline_y(h), PANEL_Z), 0.4, w * 1.8, dim, 0.4);
    }
}
/// Width of the event banner.
const BANNER: f32 = 7.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::PACK_AMBER;

    fn regular() -> Sim {
        let mut m = Meta::load(None);
        m.set_tutorial(DONE);
        let mut s = Sim::new(0.47, m);
        (s.rows, s.cols) = (24, 84);
        s
    }

    #[test]
    fn the_countdown_never_ends() {
        let mut s = regular();
        assert_eq!(s.offers.clock(), "04:59");
        assert!(!s.offers.just_extended());
        (0..299).for_each(|_| s.step_offers(1.0));
        assert_eq!(s.offers.clock(), "00:00");
        s.step_offers(1.0);
        assert_eq!(s.offers.clock(), "04:59");
        assert!(s.offers.just_extended());
        (0..6).for_each(|_| s.step_offers(1.0));
        assert!(!s.offers.just_extended());
    }

    #[test]
    fn the_pack_waits_its_turn_and_comes_once() {
        let mut s = regular();
        (0..100).for_each(|_| s.step_offers(0.1));
        assert!(!s.is_open(Panel::Pack), "not while typing");
        s.idle = 2.0;
        s.hole = 1.0;
        s.step_offers(0.1);
        assert!(!s.is_open(Panel::Pack), "not over the good bit");
        s.hole = 0.0;
        s.step_offers(0.1);
        assert!(s.is_open(Panel::Pack));
        s.close_opened();
        (0..100).for_each(|_| s.step_offers(1.0));
        assert!(!s.panel_open(), "once per launch");

        let mut calm = regular();
        (calm.calm, calm.idle) = (true, 9.0);
        (0..100).for_each(|_| calm.step_offers(0.1));
        assert!(!calm.panel_open());
        let mut new = Sim::new(0.47, Meta::load(None));
        new.idle = 9.0;
        new.meta.set_tutorial(DONE);
        (0..100).for_each(|_| new.step_offers(0.1));
        assert!(!new.panel_open(), "not on the very first launch");
    }

    #[test]
    fn a_pack_is_a_bad_deal() {
        let audio = Audio::silent();
        let mut s = regular();
        s.meta.amber = PACK_COST - 1;
        s.claim_pack(&audio);
        assert_eq!((s.meta.amber, s.meta.packs, s.meta.pulls), (PACK_COST - 1, 0, 0));
        s.meta.amber = PACK_COST;
        s.claim_pack(&audio);
        // The first egg cannot be a duplicate, so there is no refund to account for.
        assert_eq!((s.meta.amber, s.meta.packs, s.meta.pulls), (PACK_AMBER, 1, 1));
        assert!(PACK_AMBER + PULL_COST < PACK_COST);
        assert!(CONTENTS[1].starts_with(&PACK_AMBER.to_string()));
        assert_eq!(PACK_COST * 100, 80_000);
    }

    #[test]
    fn events_pay_for_the_right_command_only() {
        let mut s = regular();
        for d in 0..EVENTS.len() as i64 {
            s.meta.day_offset = d;
            let (what, times) = s.event();
            let xp = s.meta.xp;
            s.event_command(&format!("{what}x"));
            s.event_command("echo hi");
            assert_eq!(s.meta.xp, xp, "{what}");
            s.event_command(what);
            s.event_command(&format!("{what} -v"));
            assert_eq!(s.meta.xp, xp + 20 * (times - 1), "{what}");
        }
        assert!(s.floaters.iter().all(|f| f.0.starts_with('+')));
    }
}

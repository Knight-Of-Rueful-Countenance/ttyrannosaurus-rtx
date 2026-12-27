//! He is not angry. He keeps count of the days, though, and brings it up when you pause.
use super::*;
use crate::meta::{Habit, HABITS};

/// Seconds between reminders. The first of a session comes sooner.
const EVERY: f32 = 600.0;
const FIRST: f32 = 45.0;
/// Coming back after days away skips most of the queue.
const FIRST_AWAY: f32 = 6.0;
/// Only speaks when nobody is typing, and not for long.
const LULL: f32 = 3.0;
const SHOWN: f32 = 9.0;
/// Any key sends him away, once he has been up long enough to be noticed.
const LEAST: f32 = 2.0;
/// Days before a neglected habit is worth mentioning.
const NEGLECT: u32 = 2;
/// Seconds without a key before he asks where you went.
const ABANDONED: f32 = 150.0;

/// In HABITS order.
const REMINDERS: [&str; 5] = [
    "I HAVEN'T SEEN A sudo IN {} DAYS. IT'S FINE.",
    "{} DAYS WITHOUT A git commit. I TOLD EVERYONE YOU WERE BUSY.",
    "{} DAYS SINCE THE LAST METEOR. I MISS THE FEAR.",
    "NOBODY HAS CLICKED THE COOKIE IN {} DAYS. IT ASKED ABOUT YOU.",
    "NO EGGS IN {} DAYS. I SET A PLACE FOR THEM.",
];
const WAITING: [&str; 5] = [
    "ARE YOU STILL THERE?",
    "I CAN HEAR YOU TYPING IN ANOTHER WINDOW.",
    "DOES THE OTHER TERMINAL HAVE A DINOSAUR? NO REASON.",
    "TAKE YOUR TIME. I ONLY HAVE 65 MILLION YEARS.",
    "THESE REMINDERS DON'T SEEM TO BE WORKING. I'LL KEEP GOING.",
];
const AWAY: &str = "{} DAYS. I COUNTED THEM. THERE WASN'T MUCH ELSE TO DO.";
const DEAD: &str = "(HE WOULD REMIND YOU TO VISIT MORE OFTEN, BUT YOU DIDN'T.)";
const THANKS: &str = "THANK YOU. WAS THAT SO HARD?";

pub(super) struct Guilt {
    wait: f32,
    /// What he is saying, and for how long he has been saying it.
    say: Option<(String, f32)>,
    /// The last thing he asked for, until he gets it.
    asked: Option<Habit>,
    /// Bit set of habits already mentioned this session.
    mentioned: u32,
    mourned: bool,
    /// Already asked where you went, this time.
    called: bool,
}

impl Guilt {
    pub(super) fn new() -> Self {
        Guilt { wait: FIRST, say: None, asked: None, mentioned: 0, mourned: false, called: false }
    }
}

impl Sim {
    /// Test hook: neglect everything for `days`, and make him mention it at the next pause.
    pub fn neglect(&mut self, days: u32) {
        self.meta.since = [days; HABITS.len()];
        self.guilt.wait = 0.0;
    }

    pub(super) fn step_guilt(&mut self, dt: f32) {
        if let Some((_, t)) = &mut self.guilt.say {
            *t += dt;
            // Has there been a key since he opened his mouth?
            let typed = self.idle + 0.1 < *t;
            if *t > SHOWN || (*t > LEAST && typed) {
                self.guilt.say = None;
            }
        }
        if self.calm || self.alt || self.meta.tutorial != DONE || self.panel_open() || self.reveal.is_some() {
            return;
        }
        if self.meta.away > 0 {
            self.guilt.wait = self.guilt.wait.min(FIRST_AWAY);
        }
        self.guilt.wait -= dt;
        if self.idle < LULL {
            self.guilt.called = false;
        } else if self.guilt.say.is_some() {
        } else if self.guilt.wait <= 0.0 {
            self.guilt.wait = EVERY;
            self.guilt.say = self.next_reminder().map(|s| (s, 0.0));
        } else if self.idle > ABANDONED && !self.guilt.called && self.meta.lost.is_none() {
            self.guilt.called = true;
            let i = self.meta.roll(WAITING.len() as u32) as usize;
            self.guilt.say = Some((WAITING[i].into(), 0.0));
        }
    }

    fn next_reminder(&mut self) -> Option<String> {
        let away = std::mem::take(&mut self.meta.away);
        if self.meta.lost.is_some() {
            // Once is enough.
            return (!std::mem::replace(&mut self.guilt.mourned, true)).then(|| DEAD.into());
        }
        if away > 0 {
            return Some(AWAY.replace("{}", &away.to_string()));
        }
        let due: Vec<usize> =
            (0..HABITS.len()).filter(|i| self.meta.since[*i] >= NEGLECT && self.guilt.mentioned & (1 << i) == 0).collect();
        if due.is_empty() {
            return None;
        }
        // Not self.rng: that one starts the same way every launch.
        let i = due[self.meta.roll(due.len() as u32) as usize];
        self.guilt.mentioned |= 1 << i;
        self.guilt.asked = Some(HABITS[i]);
        Some(REMINDERS[i].replace("{}", &self.meta.since[i].to_string()))
    }

    /// You did the thing.
    pub(super) fn did(&mut self, h: Habit) {
        self.meta.did(h);
        if self.guilt.asked == Some(h) {
            self.guilt.asked = None;
            self.guilt.say = Some((THANKS.into(), 0.0));
        }
    }

    pub(super) fn hush(&mut self) {
        self.guilt.say = None;
    }

    pub(super) fn draw_guilt(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        if self.calm || self.alt || self.panel_open() || self.reveal.is_some() {
            return;
        }
        if let Some((say, _)) = &self.guilt.say {
            self.bubble(out, lib, say, if self.meta.lost.is_some() { "LOVE, NOBODY" } else { "LOVE, YOUR DINOSAUR" });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regular() -> Sim {
        let mut m = Meta::load(None);
        m.set_tutorial(DONE);
        Sim::new(0.47, m)
    }
    fn said(s: &Sim) -> &str {
        s.guilt.say.as_ref().map_or("", |g| &g.0)
    }

    #[test]
    fn mentions_each_thing_once_and_says_thanks() {
        let mut s = regular();
        s.neglect(3);
        s.step_guilt(0.1);
        assert_eq!(said(&s), "", "not while typing");
        s.idle = 5.0;
        let mut heard = std::collections::BTreeSet::new();
        for _ in 0..HABITS.len() {
            s.step_guilt(0.1);
            assert!(said(&s).contains("3 DAYS"), "{}", said(&s));
            assert!(heard.insert(said(&s).to_string()), "repeated himself");
            s.hush();
            s.guilt.wait = 0.0;
        }
        s.step_guilt(0.1);
        assert_eq!(said(&s), "", "nothing left to bring up");
        let h = s.guilt.asked.unwrap();
        s.did(h);
        assert_eq!(said(&s), THANKS);
        s.hush();
        s.did(h);
        assert_eq!(said(&s), "", "thanks you once");
    }

    #[test]
    fn typing_sends_him_away() {
        let mut s = regular();
        s.neglect(2);
        s.idle = 5.0;
        s.step_guilt(0.1);
        s.idle = 0.0;
        s.step_guilt(0.5);
        assert_ne!(said(&s), "", "long enough to be noticed");
        s.idle = 1.6; // that key was a while ago, but it still counts
        s.step_guilt(1.6);
        assert_eq!(said(&s), "");
    }

    #[test]
    fn nothing_to_say_to_attentive_or_calm_people() {
        let mut s = regular();
        s.guilt.wait = 0.0;
        s.idle = 5.0;
        s.step_guilt(0.1);
        assert_eq!(said(&s), "");
        s.calm = true;
        s.neglect(9);
        s.step_guilt(0.1);
        assert_eq!(said(&s), "");
        s.calm = false;
        s.meta.lost = Some(4);
        s.step_guilt(0.1);
        assert_eq!(said(&s), DEAD);
    }

    #[test]
    fn asks_where_you_went_once_per_absence() {
        let mut s = regular();
        s.idle = ABANDONED + 1.0;
        s.step_guilt(0.1);
        assert!(WAITING.contains(&said(&s)));
        s.hush();
        s.step_guilt(0.1);
        assert_eq!(said(&s), "");
        s.idle = 0.0;
        s.step_guilt(0.1);
        s.idle = ABANDONED + 1.0;
        s.step_guilt(0.1);
        assert_ne!(said(&s), "");
    }
}

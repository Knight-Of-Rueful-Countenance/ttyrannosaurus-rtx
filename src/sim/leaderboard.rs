//! The leaderboard. See league.rs for how the competition is made up.
use super::guide::tile;
use super::*;
use crate::league::{ordinal, place, LEAGUES, NEMESIS, PLACES};

impl Sim {
    /// Called now and then: says so when you overtake somebody.
    pub(super) fn step_board(&mut self) {
        let week = self.meta.week().0;
        let rows = self.meta.board();
        let now = place(&rows);
        let (was, best) = self.best_place;
        if was != week {
            self.best_place = (week, now);
        } else if now < best {
            self.best_place.1 = now;
            if self.meta.tutorial == DONE {
                if let Some(loser) = rows.get(now) {
                    self.meta.toasts.push_back(format!("YOU PASSED {}. {} PLACE!", loser.name, ordinal(now)));
                }
            }
        }
    }

    pub(super) fn report(&mut self, audio: &Audio) {
        self.meta.report();
        self.popup("REPORT RECEIVED", FIRE);
        self.meta.toasts.push_back(format!("{NEMESIS} GOT 50 XP FOR HIS TROUBLE"));
        audio.play(Sfx::Trombone, 1.0);
    }

    pub(super) fn draw_board(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        let (w, h) = self.panel_half();
        let (white, gold, dim) = ([0.75, 0.85, 1.0], [1.0, 0.6, 0.1], [0.35, 0.4, 0.55]);
        let days = ((1.0 - self.meta.week().1) * 7.0).ceil().max(1.0);
        let title = format!("{} LEAGUE", LEAGUES[self.meta.league]);
        self.fitted(out, lib, &title, vec3(0.0, h * 0.84, PANEL_Z + 0.2), 1.8, w * 1.6, gold, 0.6);
        let rules = format!("XP THIS WEEK. TOP 3 GO UP, LAST GOES DOWN. {days} DAY{} LEFT", if days == 1.0 { "" } else { "S" });
        self.fitted(out, lib, &rules, vec3(0.0, h * 0.67, PANEL_Z), 0.7, w * 1.8, dim, 0.7);
        let row = h * 1.10 / PLACES as f32;
        for (i, r) in self.meta.board().iter().enumerate() {
            let at = vec3(0.0, h * 0.53 - i as f32 * row, PANEL_Z);
            if r.you {
                out[CUBE as usize].push(tile(at - Vec3::Z * 0.3, [w * 1.94, row * 0.94, 0.12], [0.03, 0.20, 0.08], 0.4));
            }
            let col = match r.name {
                _ if r.you => [0.1, 1.0, 0.35],
                NEMESIS => [1.0, 0.2, 0.5],
                _ if i < 3 => gold,
                _ => white,
            };
            let s = format!("{:>2}  {:<17}{:<24}{:>11}", i + 1, r.name, r.bio, commas(r.xp));
            self.fitted(out, lib, &s, at, row * 0.72, w * 1.86, col, if r.you { 0.8 } else { 0.45 });
        }
        self.button(out, lib, &format!("REPORT {NEMESIS}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overtaking_is_announced_once() {
        let mut s = Sim::new(0.47, Meta::load(None));
        s.meta.set_tutorial(DONE);
        s.meta.check_day();
        s.meta.toasts.clear();
        s.step_board();
        assert!(s.meta.toasts.is_empty());
        s.meta.week_xp = 10_000_000;
        s.step_board();
        s.step_board();
        assert_eq!(s.meta.toasts.len(), 1);
        assert!(s.meta.toasts[0].ends_with("2ND PLACE!"), "{}", s.meta.toasts[0]);
    }
}

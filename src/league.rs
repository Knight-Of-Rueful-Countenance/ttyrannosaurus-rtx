//! Weekly leagues against people who do not exist. Nothing here goes near a network: every rival's
//! score is worked out from the week number and the clock, except one, who has a system.

pub const LEAGUES: [&str; 6] = ["PUDDLE", "TAR PIT", "SEDIMENT", "AMBER", "VOLCANO", "ASTEROID"];
pub const NEMESIS: &str = "xX_grep_Xx";
pub const PLACES: usize = 10;
/// Reports past this many are filed directly into the tar pit.
pub const MAX_REPORTS: u32 = 1000;

const ROCK: (&str, &str) = ("A LITERAL ROCK", "HAS NOT TYPED ANYTHING");
const RIVALS: [(&str, &str); 14] = [
    ("sudo_su", "YES, REALLY"),
    ("rm_rf_randy", "LOOKING FOR A NEW JOB"),
    ("vim_prisoner_94", "STILL IN THERE"),
    ("TabsNotSpaces", "WILL BRING IT UP"),
    ("kernel_karen", "ASKED FOR ROOT"),
    ("segfault_steve", "CORE DUMPED"),
    ("cron_jobless", "ONLY PLAYS AT 03:00"),
    ("chmod_777", "TRUSTS EVERYONE"),
    ("git_blame_greg", "IT WAS YOU"),
    ("localhost_legend", "BIG AT 127.0.0.1"),
    ("null_and_void", "UNDEFINED"),
    ("regex_rita", "NOW HAS TWO PROBLEMS"),
    ("YOUR MANAGER", "CAN SEE THIS"),
    ("exit_code_1", "TRYING HIS BEST"),
];
/// Roughly what the seven rivals score in a week in the lowest league. A keystroke is 1.
const TARGETS: [f64; 7] = [700.0, 1_600.0, 3_500.0, 7_000.0, 13_000.0, 24_000.0, 42_000.0];

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: &'static str,
    pub bio: &'static str,
    pub xp: u64,
    pub you: bool,
}

/// Weeks since the epoch, starting on Mondays.
pub fn week_of(day: i64) -> i64 {
    (day + 3).div_euclid(7)
}

/// 0-1, the same every time for the same week, so scores survive a restart.
fn hash(week: i64, i: u64) -> f64 {
    let mut x = (week as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ i.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 30)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Always ahead, never by much. Lets you get within one, then moves. Reporting him helps him.
pub fn nemesis(me: u64, reports: u32) -> u64 {
    (me / 8 + 1) * 8 + 50 * reports.min(MAX_REPORTS) as u64
}

/// The table, best first. `t` is how much of the week has passed, 0 to 1.
pub fn board(week: i64, league: usize, t: f64, me: u64, reports: u32) -> Vec<Row> {
    let t = t.clamp(0.0, 1.0);
    let mut cast: Vec<usize> = (0..RIVALS.len()).collect();
    cast.sort_by(|a, b| hash(week, *a as u64).total_cmp(&hash(week, *b as u64)));
    let mut rows = vec![
        Row { name: NEMESIS, bio: "ALWAYS ONLINE", xp: nemesis(me, reports), you: false },
        Row { name: ROCK.0, bio: ROCK.1, xp: (40.0 * t) as u64, you: false },
    ];
    for (i, target) in TARGETS.iter().enumerate() {
        let (name, bio) = RIVALS[cast[i]];
        let total = target * (1.0 + 0.5 * league as f64) * (0.8 + 0.4 * hash(week, 100 + i as u64));
        // Some start strong, some panic on Sunday.
        let pace = 0.7 + 0.8 * hash(week, 200 + i as u64);
        rows.push(Row { name, bio, xp: (total * t.powf(pace)) as u64, you: false });
    }
    // Last, so that ties go to everyone else. Including the rock.
    rows.push(Row { name: "YOU", bio: "", xp: me, you: true });
    rows.sort_by(|a, b| b.xp.cmp(&a.xp));
    rows
}

/// Where you are, counting from 1.
pub fn place(rows: &[Row]) -> usize {
    rows.iter().position(|r| r.you).map_or(rows.len(), |i| i + 1)
}

pub fn ordinal(n: usize) -> String {
    let end = match n {
        1 => "ST",
        2 => "ND",
        3 => "RD",
        _ => "TH",
    };
    format!("{n}{end}")
}

/// What finishing there pays, and the league it puts you in.
pub fn settle(league: usize, place: usize) -> (u64, usize) {
    match place {
        0..=2 => (150, (league + 1).min(LEAGUES.len() - 1)),
        3 => (100, (league + 1).min(LEAGUES.len() - 1)),
        PLACES.. => (0, league.saturating_sub(1)),
        _ => (25, league),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_ever_beats_him() {
        for week in 2900..2960 {
            for me in (0..200).chain([5_000, 77_777, 10_000_000]) {
                for t in [0.0, 0.5, 1.0] {
                    let b = board(week, 5, t, me, 0);
                    assert_eq!(b.len(), PLACES);
                    let him = b.iter().position(|r| r.name == NEMESIS).unwrap();
                    assert!(him + 1 < place(&b));
                    assert!((1..=8).contains(&(b[him].xp - me)));
                }
            }
        }
        assert_eq!(place(&board(2900, 0, 1.0, 10_000_000, 0)), 2);
        assert_eq!(nemesis(0, u32::MAX), 8 + 50_000);
    }

    #[test]
    fn rivals_only_go_up_and_differ_by_week() {
        let score = |t: f64| {
            let mut b = board(2951, 2, t, 0, 0);
            b.sort_by_key(|r| r.name);
            b.into_iter().map(|r| r.xp).collect::<Vec<_>>()
        };
        for i in 0..100 {
            let (a, b) = (score(i as f64 / 100.0), score((i + 1) as f64 / 100.0));
            assert!(a.iter().zip(&b).all(|(a, b)| a <= b));
        }
        assert_eq!(board(2951, 2, 0.4, 9, 1), board(2951, 2, 0.4, 9, 1));
        let names = |w| board(w, 0, 1.0, 0, 0).iter().map(|r| r.name).collect::<Vec<_>>();
        assert_ne!(names(2951), names(2952));
    }

    #[test]
    fn doing_nothing_loses_to_the_rock() {
        assert_eq!(place(&board(2951, 0, 1.0, 0, 0)), PLACES);
        assert_eq!(settle(3, PLACES), (0, 2));
        assert_eq!(settle(0, PLACES), (0, 0));
        assert_eq!(settle(5, 2), (150, 5));
        assert_eq!(settle(1, 3), (100, 2));
        assert_eq!(settle(1, 6), (25, 1));
    }

    #[test]
    fn weeks_start_on_monday() {
        assert_eq!(week_of(3), 0); // Sunday, 4 January 1970
        assert_eq!(week_of(4), 1);
        assert_eq!(week_of(10), 1);
    }
}

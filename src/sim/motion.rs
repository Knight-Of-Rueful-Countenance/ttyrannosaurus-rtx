//! Notices when text on the screen has moved, rather than been replaced, so that it can glide there. Without this
//! a steam train is demolished and rebuilt 22 times a second.

/// Rows down and columns right.
pub type Shift = (i32, i32);

const FAR: Shift = (2, 4);
const SPAN: usize = (FAR.1 * 2 + 1) as usize;

/// For every cell of `new`, how far its letter has come since `old`, if it has moved at all. Blanks never do.
/// Works on clumps of letters without gaps. A lone letter is only believed if `lone`: it looks like any other.
pub fn find(old: &[char], new: &[char], cols: usize, lone: bool) -> Vec<Option<Shift>> {
    let rows = new.len() / cols;
    let same = |r: usize, c: usize, s: Shift| {
        let (r0, c0) = (r as i32 - s.0, c as i32 - s.1);
        (0..rows as i32).contains(&r0) && (0..cols as i32).contains(&c0) && old[r0 as usize * cols + c0 as usize] == new[r * cols + c]
    };
    let slot = |s: Shift| (s.0 + FAR.0) as usize * SPAN + (s.1 + FAR.1) as usize;
    // Every believable way each changed clump could have moved, and how many letters agree.
    let mut clumps = vec![];
    let mut votes = [0usize; (FAR.0 * 2 + 1) as usize * SPAN];
    for r in 0..rows {
        let mut c = 0;
        while c < cols {
            let from = c;
            while c < cols && new[r * cols + c] != ' ' {
                c += 1;
            }
            let len = c - from;
            if len == 0 {
                c += 1;
                continue;
            }
            let agree = |s| (from..c).filter(|c| same(r, *c, s)).count();
            let stay = agree((0, 0));
            if stay == len || (len < 3 && !lone) {
                continue;
            }
            let mut ways = vec![];
            for dr in -FAR.0..=FAR.0 {
                for dc in -FAR.1..=FAR.1 {
                    let n = agree((dr, dc));
                    if n > stay && n * 10 >= len * 6 {
                        ways.push(((dr, dc), n));
                    }
                }
            }
            let most = ways.iter().map(|w| w.1).max().unwrap_or(0);
            // A letter or so may have changed on the way, or come in from the edge.
            ways.retain(|w| w.1 + 1 + len / 5 >= most);
            for w in &ways {
                votes[slot(w.0)] += w.1;
            }
            clumps.push((r * cols + from..r * cols + c, ways));
        }
    }
    let mut out = vec![None; new.len()];
    for (cells, ways) in clumps {
        // Things that move tend to move together, and not far.
        let best = ways.iter().map(|w| w.0).max_by_key(|s| (votes[slot(*s)], -(s.0.abs() * 2 + s.1.abs())));
        for i in cells {
            out[i] = best.filter(|s| same(i / cols, i % cols, *s));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(rows: &[&str]) -> Vec<char> {
        rows.iter().flat_map(|r| format!("{r:<12}").chars().collect::<Vec<_>>()).collect()
    }

    #[test]
    fn a_train_moves_as_one() {
        let old = screen(&["    ====  =|", "    |[]|==|_", "   /-oo--oo-"]);
        let new = screen(&["   ====  =|_", "   |[]|==|_|", "  /-oo--oo--"]);
        let m = find(&old, &new, 12, true);
        for (i, c) in new.iter().enumerate().filter(|(i, c)| i % 12 < 11 && **c != ' ') {
            assert_eq!(m[i], Some((0, -1)), "{c} at {i}");
        }
    }

    #[test]
    fn typing_is_not_movement() {
        let m = find(&screen(&["a cat"]), &screen(&["a cat s"]), 12, false);
        assert!(m.iter().all(|s| s.is_none()));
        // One letter could have come from anywhere.
        assert!(find(&screen(&["", "a"]), &screen(&["a", ""]), 12, false).iter().all(|s| s.is_none()));
        assert_eq!(find(&screen(&["", "a"]), &screen(&["a", ""]), 12, true)[0], Some((-1, 0)));
    }

    #[test]
    fn new_text_is_not_movement() {
        let m = find(&screen(&["one two", "three"]), &screen(&["abcd efgh", "wxyz"]), 12, true);
        assert!(m.iter().all(|s| s.is_none()));
    }
}

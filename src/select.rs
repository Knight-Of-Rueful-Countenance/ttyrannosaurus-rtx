//! Selecting text with the mouse, like the lesser terminals do.
use crate::pictures::is_mark;
use vt100::Screen;

/// A gap between two letters: the row, and how many columns are to the left of it.
/// Rows count from the top of the live screen, so the ones that have scrolled off are negative.
pub type Spot = (i32, u16);

#[derive(Debug, PartialEq)]
pub struct Selection {
    /// Where the mouse went down, and where it is now.
    pub from: Spot,
    pub to: Spot,
    pub text: String,
}

impl Selection {
    pub fn new(s: &mut Screen, from: Spot, to: Spot) -> Self {
        let mut x = Selection { from, to, text: String::new() };
        x.text = text(s, x.ends());
        x
    }

    pub fn ends(&self) -> (Spot, Spot) {
        (self.from.min(self.to), self.from.max(self.to))
    }

    /// The screen has changed. Stay on the same text if it only moved up. False if it is gone.
    pub fn follow(&mut self, s: &mut Screen) -> bool {
        let (a, b) = self.ends();
        let up = |p: Spot, k: i32| (p.0 - k, p.1);
        let first = self.text.lines().next().unwrap_or("").to_string();
        let k = (0..=s.size().0 as i32).find(|k| {
            // Cheap check first: the selection may be thousands of lines long.
            let line = text(s, (up(a, *k), if a.0 == b.0 { up(b, *k) } else { (a.0 - k, u16::MAX) }));
            (first.starts_with(&line) || line.starts_with(&first)) && text(s, (up(a, *k), up(b, *k))) == self.text
        });
        if let Some(k) = k {
            (self.from, self.to) = (up(self.from, k), up(self.to, k));
        }
        k.is_some()
    }
}

/// Run something on one row, wherever it has got to. The screen only shows what it is scrolled to.
fn on_row<T>(s: &mut Screen, row: i32, f: impl FnOnce(&Screen, u16) -> T) -> Option<T> {
    let was = s.scrollback();
    s.set_scrollback(row.min(0).unsigned_abs() as usize);
    let at = row + s.scrollback() as i32;
    let out = (0..s.size().0 as i32).contains(&at).then(|| f(s, at as u16));
    s.set_scrollback(was);
    out
}

fn text(s: &mut Screen, (a, b): (Spot, Spot)) -> String {
    let mut out = String::new();
    for row in a.0..=b.0 {
        let from = if row == a.0 { a.1 } else { 0 };
        let to = if row == b.0 { b.1 } else { u16::MAX };
        let got = on_row(s, row, |s, r| {
            let cols = s.size().1;
            let mut line = String::new();
            for c in from..to.min(cols) {
                match s.cell(r, c) {
                    Some(x) if x.is_wide_continuation() => {}
                    Some(x) if x.has_contents() && !x.contents().contains(is_mark) => line += x.contents(),
                    _ => line.push(' '),
                }
            }
            // The console does not always say that a line wrapped, but a full one probably did.
            let full = !s.alternate_screen() && s.cell(r, cols - 1).is_some_and(|x| x.has_contents() && x.contents() != " " && !x.contents().contains(is_mark));
            (line, s.row_wrapped(r) || full)
        });
        let Some((line, wraps)) = got else { continue };
        if row < b.0 && wraps {
            out += &line;
        } else {
            out += line.trim_end();
            if row < b.0 {
                out.push('\n');
            }
        }
    }
    out
}

/// The word at a column: anything that hangs together, so paths and addresses come out whole.
pub fn word(s: &mut Screen, row: i32, col: u16) -> Option<(Spot, Spot)> {
    on_row(s, row, |s, r| {
        let part = |c: u16| {
            let x = s.cell(r, c)?;
            // The second half of a wide letter belongs to the first.
            let ch = if x.is_wide_continuation() { 'x' } else { x.contents().chars().next().unwrap_or(' ') };
            Some(!ch.is_whitespace() && !is_mark(ch) && !"\"'`()[]{}<>|;,".contains(ch))
        };
        if !part(col)? {
            return None;
        }
        let from = (0..col).rev().take_while(|c| part(*c) == Some(true)).last().unwrap_or(col);
        let to = (col..s.size().1).take_while(|c| part(*c) == Some(true)).last()? + 1;
        Some(((row, from), (row, to)))
    })?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(rows: u16, cols: u16, s: &str) -> vt100::Parser {
        let mut p = vt100::Parser::new(rows, cols, 100);
        p.process(s.as_bytes());
        p
    }

    #[test]
    fn text_comes_out_as_it_went_in() {
        let mut p = screen(5, 10, "one two\r\nthree\r\nabcdefghijklm\r\n好的 x");
        let s = p.screen_mut();
        let get = |s: &mut Screen, a, b| Selection::new(s, a, b).text;
        assert_eq!(get(s, (0, 4), (0, 7)), "two");
        assert_eq!(get(s, (0, 7), (0, 4)), "two", "dragged backwards");
        assert_eq!(get(s, (0, 4), (1, 9)), "two\nthree");
        assert_eq!(get(s, (2, 0), (3, 3)), "abcdefghijklm", "one long line");
        assert_eq!(get(s, (4, 0), (4, 6)), "好的 x");
        assert_eq!(get(s, (0, 4), (0, 4)), "");
    }

    #[test]
    fn selection_follows_its_text() {
        let mut p = screen(3, 10, "a\r\nbb\r\ncc");
        let mut x = Selection::new(p.screen_mut(), (1, 0), (2, 2));
        assert_eq!(x.text, "bb\ncc");
        p.process(b"\r\nd\r\ne");
        assert!(x.follow(p.screen_mut()));
        assert_eq!((x.ends(), x.text.as_str()), (((-1, 0), (0, 2)), "bb\ncc"));
        // Looking around does not move it, nor does it move the view.
        p.screen_mut().set_scrollback(2);
        assert!(x.follow(p.screen_mut()));
        assert_eq!((x.ends().0, p.screen().scrollback()), ((-1, 0), 2));
        p.process(b"\x1b[H\x1b[2J");
        assert!(!x.follow(p.screen_mut()), "wiped");
    }

    #[test]
    fn words_include_paths_and_addresses() {
        let mut p = screen(3, 60, "cat \"C:\\my-dir\\a.txt\" (https://x.com/?q=1&r=2)");
        let s = p.screen_mut();
        let mut at = |c| word(s, 0, c).map(|(a, b)| text(s, (a, b)));
        assert_eq!(at(0).as_deref(), Some("cat"));
        assert_eq!(at(2).as_deref(), Some("cat"));
        assert_eq!(at(9).as_deref(), Some("C:\\my-dir\\a.txt"));
        assert_eq!(at(30).as_deref(), Some("https://x.com/?q=1&r=2"));
        assert_eq!((at(3), at(4), at(59)), (None, None, None));
    }
}

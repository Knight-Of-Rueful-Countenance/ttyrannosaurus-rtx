//! Tells programs about the mouse, if they ask: htop, vim, tmux, and a smaller one of us.
use vt100::{MouseProtocolEncoding as Encoding, MouseProtocolMode as Mode, Screen};

pub const LEFT: u32 = 0;
pub const RIGHT: u32 = 2;

#[derive(Clone, Copy, PartialEq)]
pub enum Event {
    Press(u32),
    Release(u32),
    /// On the move, perhaps with a button down.
    Move(Option<u32>),
    Wheel { up: bool },
}

pub fn wanted(s: &Screen) -> bool {
    s.mouse_protocol_mode() != Mode::None
}

/// What to send, if the program wants to know about this. Column and row count from 0.
pub fn report(s: &Screen, e: Event, (col, row): (u16, u16)) -> Option<Vec<u8>> {
    let mode = s.mouse_protocol_mode();
    let wanted = match e {
        Event::Press(_) | Event::Wheel { .. } => mode != Mode::None,
        Event::Release(_) => !matches!(mode, Mode::None | Mode::Press),
        Event::Move(Some(_)) => matches!(mode, Mode::ButtonMotion | Mode::AnyMotion),
        Event::Move(None) => mode == Mode::AnyMotion,
    };
    if !wanted {
        return None;
    }
    let sgr = s.mouse_protocol_encoding() == Encoding::Sgr;
    let code = match e {
        Event::Press(b) => b,
        // The old ways do not say which button it was.
        Event::Release(b) => if sgr { b } else { 3 },
        Event::Move(b) => 32 + b.unwrap_or(3),
        Event::Wheel { up } => if up { 64 } else { 65 },
    };
    let (x, y) = (col as u32 + 1, row as u32 + 1);
    if sgr {
        let end = if matches!(e, Event::Release(_)) { 'm' } else { 'M' };
        return Some(format!("\x1b[<{code};{x};{y}{end}").into_bytes());
    }
    let mut out = b"\x1b[M".to_vec();
    for n in [code, x, y] {
        let n = n + 32;
        match s.mouse_protocol_encoding() {
            Encoding::Utf8 => out.extend(char::from_u32(n).filter(|_| n < 2048)?.to_string().bytes()),
            // Further than one byte can say.
            _ => out.push(u8::try_from(n).ok()?),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(modes: &str, e: Event, at: (u16, u16)) -> Option<String> {
        let mut p = vt100::Parser::new(5, 5, 0);
        p.process(modes.as_bytes());
        report(p.screen(), e, at).map(|b| b.iter().map(|b| *b as char).collect())
    }

    #[test]
    fn programs_hear_what_they_asked_for() {
        let (press, release, drag, hover) = (Event::Press(LEFT), Event::Release(LEFT), Event::Move(Some(LEFT)), Event::Move(None));
        let heard = |modes: &str| [press, release, drag, hover].map(|e| ask(modes, e, (0, 0)).is_some());
        assert_eq!(heard(""), [false; 4]);
        assert_eq!(heard("\x1b[?9h"), [true, false, false, false]);
        assert_eq!(heard("\x1b[?1000h"), [true, true, false, false]);
        assert_eq!(heard("\x1b[?1002h"), [true, true, true, false]);
        assert_eq!(heard("\x1b[?1003h"), [true; 4]);
        assert_eq!(heard("\x1b[?1003h\x1b[?1003l"), [false; 4]);
    }

    #[test]
    fn reports_look_as_they_should() {
        let sgr = |e| ask("\x1b[?1003h\x1b[?1006h", e, (299, 4)).unwrap();
        assert_eq!(sgr(Event::Press(LEFT)), "\x1b[<0;300;5M");
        assert_eq!(sgr(Event::Release(RIGHT)), "\x1b[<2;300;5m");
        assert_eq!(sgr(Event::Move(None)), "\x1b[<35;300;5M");
        assert_eq!(sgr(Event::Move(Some(LEFT))), "\x1b[<32;300;5M");
        assert_eq!(sgr(Event::Wheel { up: false }), "\x1b[<65;300;5M");
        let old = |e, at| ask("\x1b[?1000h", e, at);
        assert_eq!(old(Event::Press(LEFT), (0, 1)).unwrap(), "\x1b[M !\"");
        assert_eq!(old(Event::Release(LEFT), (0, 1)).unwrap(), "\x1b[M#!\"");
        assert_eq!(old(Event::Press(LEFT), (250, 0)), None, "too far to say");
        assert_eq!(ask("\x1b[?1000h\x1b[?1005h", Event::Press(LEFT), (250, 0)).unwrap(), "\x1b[M \u{c4}\u{9b}!");
    }
}

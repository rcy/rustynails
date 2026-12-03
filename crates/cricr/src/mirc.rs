//! mIRC/IRC control-code parsing.
//!
//! Turns formatted message text into styled spans, dropping the control
//! characters themselves. Colors use the standard mIRC palette, including the
//! fixed 16-98 extended range.

use std::iter::Peekable;
use std::str::Chars;

use emacs::buffer::{Color, Span, Style};

const BASIC: [u32; 16] = [
    0xffffff, 0x000000, 0x00007f, 0x009300, 0xff0000, 0x7f0000, 0x9c009c, 0xfc7f00, 0xffff00,
    0x00fc00, 0x009393, 0x00ffff, 0x0000fc, 0xff00ff, 0x7f7f7f, 0xd2d2d2,
];

const EXTENDED: [u32; 83] = [
    0x470000, 0x472100, 0x474700, 0x324700, 0x004700, 0x00472c, 0x004747, 0x002747, 0x000047,
    0x2e0047, 0x470047, 0x47002a, 0x740000, 0x743a00, 0x747400, 0x517400, 0x007400, 0x007449,
    0x007474, 0x004074, 0x000074, 0x4b0074, 0x740074, 0x740045, 0xb50000, 0xb56300, 0xb5b500,
    0x7db500, 0x00b500, 0x00b571, 0x00b5b5, 0x0063b5, 0x0000b5, 0x7500b5, 0xb500b5, 0xb5006b,
    0xff0000, 0xff8c00, 0xffff00, 0xb2ff00, 0x00ff00, 0x00ffa0, 0x00ffff, 0x008cff, 0x0000ff,
    0xa500ff, 0xff00ff, 0xff0098, 0xff5959, 0xffb459, 0xffff71, 0xcfff60, 0x6fff6f, 0x65ffc9,
    0x6dffff, 0x59b4ff, 0x5959ff, 0xc459ff, 0xff66ff, 0xff59bc, 0xff9c9c, 0xffd39c, 0xffff9c,
    0xe2ff9c, 0x9cff9c, 0x9cffdb, 0x9cffff, 0x9cd3ff, 0x9c9cff, 0xdc9cff, 0xff9cff, 0xff94d3,
    0x000000, 0x131313, 0x282828, 0x363636, 0x4d4d4d, 0x656565, 0x818181, 0x9f9f9f, 0xbcbcbc,
    0xe2e2e2, 0xffffff,
];

/// Parse `text`, applying mIRC formatting on top of `base`.
pub fn spans(text: &str, base: Style) -> Vec<Span> {
    let mut out = Vec::new();
    let mut run = String::new();
    let mut style = base;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\u{02}' => {
                flush(&mut out, &mut run, style);
                style.bold = !style.bold;
            }
            '\u{1d}' => {
                flush(&mut out, &mut run, style);
                style.italic = !style.italic;
            }
            '\u{1f}' => {
                flush(&mut out, &mut run, style);
                style.underline = !style.underline;
            }
            '\u{1e}' => {
                flush(&mut out, &mut run, style);
                style.strikethrough = !style.strikethrough;
            }
            '\u{16}' => {
                flush(&mut out, &mut run, style);
                style.reverse = !style.reverse;
            }
            '\u{0f}' => {
                flush(&mut out, &mut run, style);
                style = base;
            }
            '\u{03}' => {
                flush(&mut out, &mut run, style);
                if let Some(comma) = parse_color(&mut chars, &mut style, base) {
                    run.push(comma);
                }
            }
            '\u{04}' => {
                flush(&mut out, &mut run, style);
                if let Some(comma) = parse_hex_color(&mut chars, &mut style, base) {
                    run.push(comma);
                }
            }
            '\u{11}' => {
                flush(&mut out, &mut run, style);
            }
            _ => run.push(ch),
        }
    }
    flush(&mut out, &mut run, style);
    out
}

fn flush(out: &mut Vec<Span>, run: &mut String, style: Style) {
    if !run.is_empty() {
        out.push(Span::new(std::mem::take(run), style));
    }
}

fn parse_color(chars: &mut Peekable<Chars<'_>>, style: &mut Style, base: Style) -> Option<char> {
    let Some(fg) = parse_digits(chars) else {
        style.color = base.color;
        style.bg = base.bg;
        return take_comma(chars);
    };
    style.color = palette(fg, base.color);
    if chars.peek() != Some(&',') {
        return None;
    }
    chars.next();
    match parse_digits(chars) {
        Some(bg) => {
            style.bg = palette(bg, base.bg);
            None
        }
        None => Some(','),
    }
}

fn parse_hex_color(
    chars: &mut Peekable<Chars<'_>>,
    style: &mut Style,
    base: Style,
) -> Option<char> {
    let Some(fg) = parse_hex(chars) else {
        style.color = base.color;
        style.bg = base.bg;
        return take_comma(chars);
    };
    style.color = fg;
    if chars.peek() != Some(&',') {
        return None;
    }
    chars.next();
    match parse_hex(chars) {
        Some(bg) => {
            style.bg = bg;
            None
        }
        None => Some(','),
    }
}

fn take_comma(chars: &mut Peekable<Chars<'_>>) -> Option<char> {
    (chars.peek() == Some(&',')).then(|| chars.next()).flatten()
}

fn parse_digits(chars: &mut Peekable<Chars<'_>>) -> Option<u16> {
    let mut value = 0u16;
    let mut count = 0;
    while count < 2 {
        let Some(digit) = chars.peek().and_then(|c| c.to_digit(10)) else {
            break;
        };
        chars.next();
        value = value * 10 + digit as u16;
        count += 1;
    }
    (count > 0).then_some(value)
}

fn parse_hex(chars: &mut Peekable<Chars<'_>>) -> Option<Color> {
    let mut value = 0u32;
    for _ in 0..6 {
        let digit = chars.peek().and_then(|c| c.to_digit(16))?;
        chars.next();
        value = value * 16 + digit;
    }
    Some(rgb(value))
}

fn palette(index: u16, fallback: Color) -> Color {
    match index {
        0..=15 => rgb(BASIC[index as usize]),
        16..=98 => rgb(EXTENDED[(index - 16) as usize]),
        _ => fallback,
    }
}

fn rgb(value: u32) -> Color {
    Color::Rgb(
        (value >> 16) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: Style = Style::fg(Color::White);

    fn styled(text: &str) -> Vec<Span> {
        spans(text, BASE)
    }

    fn texts(spans: &[Span]) -> String {
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    #[test]
    fn plain_text_is_unchanged() {
        let out = styled("hello world");
        assert_eq!(out, vec![Span::new("hello world", BASE)]);
    }

    #[test]
    fn basic_foreground_color() {
        let out = styled("\u{03}4red\u{03}");
        assert_eq!(texts(&out), "red");
        assert_eq!(out[0].style.color, Color::Rgb(0xff, 0x00, 0x00));
    }

    #[test]
    fn background_color_and_two_digit_indexes() {
        let out = styled("\u{03}12,4blue\u{03}");
        assert_eq!(texts(&out), "blue");
        assert_eq!(out[0].style.color, Color::Rgb(0x00, 0x00, 0xfc));
        assert_eq!(out[0].style.bg, Color::Rgb(0xff, 0x00, 0x00));
    }

    #[test]
    fn extended_palette() {
        let out = styled("\u{03}16dark\u{03}");
        assert_eq!(out[0].style.color, Color::Rgb(0x47, 0x00, 0x00));
    }

    #[test]
    fn color_99_restores_base_colors() {
        let out = styled("\u{03}4red\u{03}99plain");
        assert_eq!(texts(&out), "redplain");
        assert_eq!(out[1].style.color, BASE.color);
        assert_eq!(out[1].style.bg, BASE.bg);
    }

    #[test]
    fn foreground_only_keeps_the_background() {
        let out = styled("\u{03}3,4one\u{03}8two\u{03}");
        assert_eq!(out[0].style.bg, Color::Rgb(0xff, 0x00, 0x00));
        assert_eq!(out[1].style.color, Color::Rgb(0xff, 0xff, 0x00));
        assert_eq!(out[1].style.bg, Color::Rgb(0xff, 0x00, 0x00));
    }

    #[test]
    fn hex_colors() {
        let out = styled("\u{04}ff8000,0000ffhex\u{04}");
        assert_eq!(texts(&out), "hex");
        assert_eq!(out[0].style.color, Color::Rgb(0xff, 0x80, 0x00));
        assert_eq!(out[0].style.bg, Color::Rgb(0x00, 0x00, 0xff));
    }

    #[test]
    fn toggles_apply_and_reset() {
        let out =
            styled("\u{02}b\u{02}\u{1d}i\u{1d}\u{1f}u\u{1f}\u{1e}s\u{1e}\u{16}r\u{16}\u{0f}plain");
        assert_eq!(texts(&out), "biusrplain");
        assert!(out[0].style.bold);
        assert!(out[1].style.italic);
        assert!(out[2].style.underline);
        assert!(out[3].style.strikethrough);
        assert!(out[4].style.reverse);
        assert_eq!(out[5].style, BASE);
    }

    #[test]
    fn color_reset_keeps_other_attributes() {
        let out = styled("\u{02}\u{03}4bold red\u{03}still bold");
        assert_eq!(texts(&out), "bold redstill bold");
        assert!(out[0].style.bold);
        assert_eq!(out[0].style.color, Color::Rgb(0xff, 0x00, 0x00));
        assert!(out[1].style.bold);
        assert_eq!(out[1].style.color, BASE.color);
    }

    #[test]
    fn trailing_comma_is_literal() {
        let out = styled("\u{03}4,\u{03}");
        assert_eq!(texts(&out), ",");
        assert_eq!(out[0].style.color, Color::Rgb(0xff, 0x00, 0x00));
    }

    #[test]
    fn malformed_hex_resets_and_leaves_text() {
        let out = styled("\u{04}xyz");
        assert_eq!(texts(&out), "xyz");
        assert_eq!(out[0].style.color, BASE.color);
    }
}

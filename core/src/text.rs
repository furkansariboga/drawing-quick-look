//! Text: code pages, escapes, and the formatting inside of MTEXT.

use crate::dos;
use encoding_rs::{Encoding, UTF_8};

/// Longer than any real label; protects the layout.
pub const MAX_TEXT: usize = 100_000;

#[derive(Clone, Copy)]
pub enum CodePage {
    Known(&'static Encoding),
    Dos(&'static str),
}

impl CodePage {
    /// `$DWGCODEPAGE`, such as "ANSI_1254". Files since 2007 (AC1021) use UTF-8, which
    /// `decode` tries first. Some programs write the code page into those files too.
    pub fn new(name: &str, version: &str) -> CodePage {
        let digits: String = name.chars().filter(char::is_ascii_digit).collect();
        if digits.is_empty() && version >= "AC1021" && version.starts_with("AC") {
            return CodePage::Known(UTF_8);
        }
        let label = match &digits[..] {
            "437" => return CodePage::Dos(dos::CP437),
            "850" => return CodePage::Dos(dos::CP850),
            "852" => return CodePage::Dos(dos::CP852),
            "857" => return CodePage::Dos(dos::CP857),
            "866" => "ibm866",
            "874" => "windows-874",
            "932" => "shift_jis",
            "936" => "gbk",
            "949" | "1361" => "euc-kr",
            "950" => "big5",
            "1250" => "windows-1250",
            "1251" => "windows-1251",
            "1253" => "windows-1253",
            "1254" => "windows-1254",
            "1255" => "windows-1255",
            "1256" => "windows-1256",
            "1257" => "windows-1257",
            "1258" => "windows-1258",
            _ => "windows-1252",
        };
        CodePage::Known(Encoding::for_label(label.as_bytes()).unwrap_or(UTF_8))
    }

    pub fn decode(self, bytes: &[u8]) -> String {
        let mut end = bytes.len().min(MAX_TEXT);
        // Don't cut a UTF-8 character apart.
        while end < bytes.len() && end + 4 > MAX_TEXT && bytes[end] & 0xC0 == 0x80 {
            end -= 1;
        }
        let bytes = &bytes[..end];
        // Many programs write UTF-8 whatever the header says. Text of another
        // code page is almost never valid UTF-8 by accident.
        if let Ok(text) = std::str::from_utf8(bytes) {
            return text.to_owned();
        }
        match self {
            CodePage::Known(encoding) => encoding.decode_without_bom_handling(bytes).0.into_owned(),
            CodePage::Dos(table) => bytes
                .iter()
                .map(|&b| if b < 128 { b as char } else { table.chars().nth(usize::from(b) - 128).unwrap_or('?') })
                .collect(),
        }
    }
}

/// Reads `\U+00E7` and `\M+1XXXX` at the start of `rest` (after the backslash).
fn coded_character(rest: &[char]) -> Option<(char, usize)> {
    let hex = |from: usize, n: usize| -> Option<u32> {
        let digits: String = rest.get(from..from + n)?.iter().collect();
        u32::from_str_radix(&digits, 16).ok()
    };
    match rest {
        ['U' | 'u', '+', ..] => Some((char::from_u32(hex(2, 4)?)?, 6)),
        ['M' | 'm', '+', page, ..] => {
            let page = match page {
                '1' => "932",
                '2' => "950",
                '3' => "949",
                '4' => "1361",
                '5' => "936",
                _ => return None,
            };
            let code = hex(3, 4)? as u16;
            let CodePage::Known(encoding) = CodePage::new(page, "") else { return None };
            let bytes = code.to_be_bytes();
            let bytes = if bytes[0] == 0 { &bytes[1..] } else { &bytes[..] };
            Some((encoding.decode_without_bom_handling(bytes).0.chars().next()?, 7))
        }
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    Sans,
    /// Stands in for the fonts that are made of single strokes.
    Thin,
    Serif,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    pub family: Family,
    pub bold: bool,
    pub italic: bool,
}

impl Font {
    /// From a font file, or the name of a font.
    pub fn named(name: &str) -> Font {
        let name = name.to_lowercase();
        let has = |parts: &[&str]| parts.iter().any(|p| name.contains(p));
        let family = if has(&["times", "roman", "serif", "georgia", "garamond", "cambria", "bookman"]) && !has(&["sans", ".shx", "romans", "romand"]) {
            Family::Serif
        } else if has(&["courier", "mono", "consola"]) {
            Family::Mono
        } else if name.ends_with(".ttf") || name.ends_with(".otf") || name.ends_with(".ttc") || has(&["arial", "helvet", "verdana", "tahoma", "calibri", "sans"]) {
            Family::Sans
        } else {
            Family::Thin
        };
        let stem = name.split('.').next().unwrap_or("");
        Font {
            family,
            bold: has(&["bold"]) || matches!(stem, "arialbd" | "arialbi" | "timesbd" | "timesbi" | "calibrib"),
            italic: has(&["italic", "oblique"]) || matches!(stem, "ariali" | "arialbi" | "timesi" | "timesbi" | "calibrii"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextColor {
    Aci(i64),
    Rgb([u8; 3]),
}

/// How a piece of text looks. Sizes are relative to the text height of the object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    pub height: f64,
    pub width: f64,
    /// In degrees.
    pub oblique: f64,
    pub tracking: f64,
    pub font: Font,
    pub color: Option<TextColor>,
    pub underline: bool,
    pub overline: bool,
    pub strike: bool,
    /// 0 bottom, 1 middle, 2 top
    pub align: u8,
}

impl Format {
    pub fn new(font: Font) -> Format {
        Format {
            height: 1.0,
            width: 1.0,
            oblique: 0.0,
            tracking: 1.0,
            font,
            color: None,
            underline: false,
            overline: false,
            strike: false,
            align: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Char(char, Format),
    Break,
    /// The rest starts in the next column, if there are any.
    NextColumn,
    /// A fraction or a tolerance: above, below, and whether there is a line between.
    Stack(String, String, bool, Format),
    /// For the paragraph: 'l', 'c', 'r' or 'j'
    Align(char),
}

/// TEXT and ATTRIB: only `%%` codes.
pub fn plain(text: &str, format: Format) -> Vec<Item> {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut format, mut i) = (Vec::with_capacity(c.len()), format, 0);
    while i < c.len() {
        if c[i] == '\\' {
            if let Some((ch, n)) = coded_character(&c[i + 1..]) {
                out.push(Item::Char(ch, format));
                i += 1 + n;
                continue;
            }
        }
        if c[i] == '^' && i + 1 < c.len() {
            // A control character; "^ " is the character itself.
            out.push(Item::Char(if c[i + 1] == ' ' { '^' } else { ' ' }, format));
            i += 2;
            continue;
        }
        if c[i] == '%' && c.get(i + 1) == Some(&'%') {
            i += 2;
            let digits: String = c[i..].iter().take(3).take_while(|d| d.is_ascii_digit()).collect();
            if !digits.is_empty() {
                i += digits.len();
                out.push(Item::Char(digits.parse::<u8>().map_or('?', char::from), format));
                continue;
            }
            let Some(code) = c.get(i) else { break };
            i += 1;
            match code.to_ascii_lowercase() {
                'd' => out.push(Item::Char('°', format)),
                'p' => out.push(Item::Char('±', format)),
                'c' => out.push(Item::Char('⌀', format)),
                'u' => format.underline = !format.underline,
                'o' => format.overline = !format.overline,
                'k' => format.strike = !format.strike,
                '%' => out.push(Item::Char('%', format)),
                _ => {}
            }
            continue;
        }
        out.push(Item::Char(c[i], format));
        i += 1;
    }
    out
}

/// MTEXT, with its `\` codes and groups in braces.
pub fn formatted(text: &str, format: Format, height: f64) -> Vec<Item> {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut now, mut i) = (Vec::with_capacity(c.len()), format, 0);
    let mut groups: Vec<Format> = vec![];
    let limit = |n: f64, lo: f64, hi: f64| if n.is_finite() { n.clamp(lo, hi) } else { 1.0 };
    while i < c.len() {
        let ch = c[i];
        i += 1;
        match ch {
            '{' => groups.push(now),
            '}' => now = groups.pop().unwrap_or(now),
            '\n' => out.push(Item::Break),
            '\r' => {}
            '\t' => out.push(Item::Char(' ', now)),
            '^' if i < c.len() => {
                match c[i] {
                    'J' => out.push(Item::Break),
                    'I' => out.extend([Item::Char(' ', now), Item::Char(' ', now)]),
                    ' ' => out.push(Item::Char('^', now)),
                    _ => {}
                }
                i += 1;
            }
            '%' if c.get(i) == Some(&'%') && c.get(i + 1).is_some() => {
                let end = (i + 1 + c[i + 1..].iter().take(3).take_while(|d| d.is_ascii_digit()).count()).max(i + 2);
                let part: String = c[i - 1..end].iter().collect();
                out.extend(plain(&part, now));
                i = end;
            }
            '\\' => {
                if let Some((ch, n)) = coded_character(&c[i..]) {
                    out.push(Item::Char(ch, now));
                    i += n;
                    continue;
                }
                let Some(&code) = c.get(i) else { break };
                i += 1;
                if "ACcfFHQSTWp".contains(code) {
                    let mut value = String::new();
                    while i < c.len() && c[i] != ';' {
                        if code == 'S' && c[i] == '\\' && i + 1 < c.len() {
                            i += 1; // an escaped character of a fraction
                        }
                        value.push(c[i]);
                        i += 1;
                    }
                    i += 1;
                    let number = || value.trim_end_matches(['x', 'X']).trim().parse::<f64>().unwrap_or(1.0);
                    match code {
                        'A' => now.align = value.trim().parse::<u8>().unwrap_or(0).min(2),
                        'C' => now.color = value.trim().parse().ok().map(TextColor::Aci),
                        'c' => {
                            now.color = value.trim().parse::<u32>().ok().map(|n| TextColor::Rgb([n as u8, (n >> 8) as u8, (n >> 16) as u8]));
                        }
                        'f' | 'F' => {
                            let mut parts = value.split('|');
                            now.font = Font::named(parts.next().unwrap_or(""));
                            if code == 'f' && now.font.family == Family::Thin {
                                now.font.family = Family::Sans; // a name, not a file
                            }
                            for p in parts {
                                match p {
                                    "b1" => now.font.bold = true,
                                    "i1" => now.font.italic = true,
                                    _ => {}
                                }
                            }
                        }
                        'H' if value.ends_with(['x', 'X']) => now.height = limit(now.height * number(), 0.01, 100.0),
                        'H' => now.height = limit(number() / height, 0.01, 100.0),
                        'Q' => now.oblique = limit(number(), -80.0, 80.0),
                        'T' => now.tracking = limit(number(), 0.5, 4.0),
                        'W' => now.width = limit(number(), 0.05, 20.0),
                        'S' => {
                            let split = value.find(['/', '#', '^']);
                            let (above, below, line) = match split {
                                Some(at) => (&value[..at], &value[at + 1..], !value[at..].starts_with('^')),
                                None => (&value[..], "", false),
                            };
                            out.push(Item::Stack(above.trim().into(), below.trim().into(), line, now));
                        }
                        _ => {
                            // Of the paragraph settings, only the alignment matters.
                            for part in value.split(',') {
                                if let Some(a) = part.strip_prefix('q').and_then(|a| a.chars().next()) {
                                    out.push(Item::Align(a));
                                } else if let Some(at) = part.find('q').filter(|_| part.starts_with('x')) {
                                    out.extend(part[at + 1..].chars().next().map(Item::Align));
                                }
                            }
                        }
                    }
                    continue;
                }
                match code {
                    'P' | 'X' => out.push(Item::Break),
                    'N' => out.push(Item::NextColumn),
                    '~' => out.push(Item::Char('\u{a0}', now)),
                    'L' => now.underline = true,
                    'l' => now.underline = false,
                    'O' => now.overline = true,
                    'o' => now.overline = false,
                    'K' => now.strike = true,
                    'k' => now.strike = false,
                    other => out.push(Item::Char(other, now)),
                }
            }
            c if c.is_control() => {}
            c => out.push(Item::Char(c, now)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format() -> Format {
        Format::new(Font::named("arial.ttf"))
    }
    fn letters(items: &[Item]) -> String {
        items
            .iter()
            .map(|i| match i {
                Item::Char(c, _) => c.to_string(),
                Item::Break | Item::NextColumn => "\n".into(),
                Item::Stack(a, b, line, _) => format!("[{a}{}{b}]", if *line { "/" } else { " " }),
                Item::Align(a) => format!("<{a}>"),
            })
            .collect()
    }

    #[test]
    fn turkish_in_every_encoding() {
        let word = "İĞÜŞÖÇığüşöç";
        assert_eq!(CodePage::new("ANSI_1254", "AC1015").decode(b"\xdd\xd0\xdc\xde\xd6\xc7\xfd\xf0\xfc\xfe\xf6\xe7"), word);
        assert_eq!(CodePage::new("dos857", "AC1009").decode(b"\x98\xa6\x9a\x9e\x99\x80\x8d\xa7\x81\x9f\x94\x87"), word);
        assert_eq!(CodePage::new("ANSI_1252", "AC1009").decode(word.as_bytes()), word);
        assert_eq!(CodePage::new("ANSI_1254", "AC1032").decode(word.as_bytes()), word);
        assert_eq!(CodePage::new("ANSI_1254", "AC1032").decode(b"\xdd\xfe"), "İş");
        let long = "a".repeat(MAX_TEXT - 1) + "ş";
        assert_eq!(CodePage::new("ANSI_1252", "AC1032").decode(long.as_bytes()), long[..MAX_TEXT - 1]);
        assert_eq!(letters(&plain(r"\U+0130\U+015F", format())), "İş");
    }

    #[test]
    fn percent_codes() {
        assert_eq!(letters(&plain("%%c10 %%p0.1 45%%d 100%%% %%065", format())), "⌀10 ±0.1 45° 100% A");
        assert_eq!(letters(&plain("%%", format())), "");
    }

    #[test]
    fn formatting() {
        let items = formatted(r"{\fTimes New Roman|b1|i0;\H2x;Big}\Psmall \S1/2; \S+0.1^-0.2; \\ \{x\} %%c5\pxqc;", format(), 2.5);
        assert_eq!(letters(&items), "Big\nsmall [1/2] [+0.1 -0.2] \\ {x} ⌀5<c>");
        let Item::Char(_, big) = items[0] else { panic!() };
        assert_eq!((big.height, big.font.family, big.font.bold), (2.0, Family::Serif, true));
        assert!(matches!(items[5], Item::Char('m', f) if f == format()));
    }
}

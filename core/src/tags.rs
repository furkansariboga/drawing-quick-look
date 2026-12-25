//! A DXF file as pairs of a group code and a value, from text or binary files.

use crate::geom::MAX_COORDINATE;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    Text(&'a [u8]),
    Integer(i64),
    Real(f64),
}

#[derive(Clone, Copy, Debug)]
pub struct Tag<'a> {
    pub code: i32,
    pub value: Value<'a>,
}

impl<'a> Tag<'a> {
    pub fn bytes(&self) -> &'a [u8] {
        match self.value {
            Value::Text(t) => t,
            _ => b"",
        }
    }
    pub fn is(&self, code: i32, text: &str) -> bool {
        self.code == code && self.bytes().trim_ascii().eq_ignore_ascii_case(text.as_bytes())
    }
    /// `None` for anything that is not a usable number.
    pub fn number(&self) -> Option<f64> {
        let n = match self.value {
            Value::Real(r) => r,
            Value::Integer(i) => i as f64,
            Value::Text(t) => real(t)?,
        };
        (n.abs() <= MAX_COORDINATE).then_some(n)
    }
    pub fn integer(&self) -> Option<i64> {
        match self.value {
            Value::Integer(i) => Some(i),
            Value::Text(t) => {
                let t = std::str::from_utf8(t.trim_ascii()).ok()?;
                t.parse().ok().or_else(|| self.number().map(|n| n as i64))
            }
            Value::Real(_) => self.number().map(|n| n as i64),
        }
    }
}

fn real(text: &[u8]) -> Option<f64> {
    let t = std::str::from_utf8(text.trim_ascii()).ok()?;
    if let Ok(n) = t.parse() {
        return Some(n);
    }
    // Some programs write a decimal comma, or a Fortran exponent.
    if t.len() > 64 {
        return None;
    }
    t.replace(',', ".").replace(['D', 'd'], "e").parse().ok()
}

const SENTINEL: &[u8] = b"AutoCAD Binary DXF\r\n\x1a\0";

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Text,
    /// Group codes of one byte, before release 13.
    OldBinary,
    Binary,
}

pub struct Tags<'a> {
    data: &'a [u8],
    at: usize,
    format: Format,
    /// The file ended in the middle of something, or has something else than tags.
    pub damaged: bool,
}

impl<'a> Tags<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        if let Some(rest) = data.strip_prefix(SENTINEL) {
            // The first tag is 0, "SECTION" (or a comment, 999).
            let wide = rest.len() > 1 && (rest[1] == 0 || rest[1] == 3);
            return Tags { data: rest, at: 0, format: if wide { Format::Binary } else { Format::OldBinary }, damaged: false };
        }
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
        Tags { data, at: 0, format: Format::Text, damaged: false }
    }

    fn line(&mut self) -> Option<&'a [u8]> {
        let rest = self.data.get(self.at..).filter(|r| !r.is_empty())?;
        let end = rest.iter().position(|&b| b == b'\n' || b == b'\r').unwrap_or(rest.len());
        let ending = &rest[end..];
        // The first one is in files that were converted for Windows twice.
        self.at += end + if ending.starts_with(b"\r\r\n") { 3 } else if ending.starts_with(b"\r\n") { 2 } else { 1 };
        Some(&rest[..end])
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let part = self.data.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(part)
    }
    fn small(&mut self) -> Option<i64> {
        self.take(2).map(|b| i64::from(i16::from_le_bytes([b[0], b[1]])))
    }

    fn text_tag(&mut self) -> Option<Tag<'a>> {
        // Empty lines between the tags occur in files that went through editors.
        let mut code = self.line()?.trim_ascii();
        while code.is_empty() {
            code = self.line()?.trim_ascii();
        }
        if code == b"\x1a" {
            return None; // the end of a DOS text file
        }
        let parsed = std::str::from_utf8(code).ok().and_then(|c| c.parse::<i32>().ok());
        let (Some(code), Some(value)) = (parsed, self.line()) else {
            self.damaged = true;
            return None;
        };
        Some(Tag { code, value: Value::Text(value) })
    }

    fn binary_value(&mut self, code: i32) -> Option<Value<'a>> {
        Some(match code {
            10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059 => {
                Value::Real(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
            }
            60..=79 | 170..=179 | 270..=289 | 370..=389 | 400..=409 | 1060..=1070 => Value::Integer(self.small()?),
            90..=99 | 420..=429 | 440..=459 | 1071 => Value::Integer(i64::from(i32::from_le_bytes(self.take(4)?.try_into().ok()?))),
            160..=169 => Value::Integer(i64::from_le_bytes(self.take(8)?.try_into().ok()?)),
            290..=299 => Value::Integer(i64::from(self.take(1)?[0])),
            310..=319 | 1004 => {
                let n = self.take(1)?[0];
                Value::Text(self.take(usize::from(n))?)
            }
            _ => {
                let rest = self.data.get(self.at..)?;
                let end = rest.iter().position(|&b| b == 0)?;
                self.at += end + 1;
                Value::Text(&rest[..end])
            }
        })
    }

    fn binary_tag(&mut self) -> Option<Tag<'a>> {
        if self.at >= self.data.len() {
            return None;
        }
        let mut read = || {
            let code = if self.format == Format::Binary {
                self.small()?
            } else {
                match self.take(1)?[0] {
                    255 => self.small()?,
                    code => i64::from(code),
                }
            } as i32;
            Some(Tag { code, value: self.binary_value(code)? })
        };
        let tag = read().filter(|t| (-10..=1071).contains(&t.code));
        self.damaged |= tag.is_none();
        tag
    }
}

impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;
    fn next(&mut self) -> Option<Tag<'a>> {
        loop {
            let tag = if self.format == Format::Text { self.text_tag() } else { self.binary_tag() };
            match tag {
                Some(Tag { code: 999, .. }) => continue, // a comment
                None => self.at = self.data.len(),
                _ => {}
            }
            return tag;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_ends_and_comments() {
        for text in ["999\nhi\n  0\nLINE\n 10\n1.5\n", "  0\r\nLINE\r\n\r\n 10\r\n1.5", "0\rLINE\r10\r1,5\r", "0\r\r\nLINE\r\r\n10\r\r\n1.5\r\r\n"] {
            let mut t = Tags::new(text.as_bytes());
            assert!(t.next().unwrap().is(0, "line"));
            assert_eq!(t.next().unwrap().number(), Some(1.5));
            assert!(t.next().is_none() && !t.damaged);
        }
    }

    #[test]
    fn numbers() {
        let n = |s: &'static str| Tag { code: 10, value: Value::Text(s.as_bytes()) }.number();
        assert_eq!(n(" -2.5E+01 "), Some(-25.0));
        assert_eq!(n("1.0D2"), Some(100.0));
        for bad in ["nan", "inf", "-infinity", "1e999", "1e16", "", "x"] {
            assert_eq!(n(bad), None, "{bad}");
        }
    }
}

//! Places the characters of a text. Coordinates are relative to its start, with
//! y pointing up.

use crate::fill::{self, Point, Triangles};
use crate::model::Outline;
use crate::text::{Font, Format, Item, TextColor};
use std::collections::HashMap;
use std::rc::Rc;

pub struct Glyph {
    pub advance: f64,
    pub area: Triangles,
}

pub struct Glyphs<'a> {
    font: &'a dyn Fn(char, Font) -> Option<Outline>,
    known: HashMap<(char, Font), Rc<Glyph>>,
}

const MAX_GLYPHS: usize = 20_000;

impl<'a> Glyphs<'a> {
    pub fn new(font: &'a dyn Fn(char, Font) -> Option<Outline>) -> Self {
        Glyphs { font, known: HashMap::new() }
    }

    pub fn get(&mut self, c: char, font: Font) -> Rc<Glyph> {
        if let Some(g) = self.known.get(&(c, font)) {
            return g.clone();
        }
        let boxed = || {
            let contours = if c.is_whitespace() { vec![] } else { vec![vec![[0.05, 0.0], [0.65, 0.0], [0.65, 1.0], [0.05, 1.0]]] };
            Outline { advance: 0.75, contours }
        };
        let outline = (self.font)(c, font).filter(|o| o.advance.is_finite() && o.contours.iter().flatten().flatten().all(|v| v.is_finite()));
        let outline = outline.unwrap_or_else(boxed);
        let contours: Vec<Vec<Point>> = outline.contours.iter().map(|c| c.iter().map(|p| p.map(f64::from)).collect()).collect();
        let area = fill::triangulate(&contours, true).unwrap_or_default();
        let glyph = Rc::new(Glyph { advance: f64::from(outline.advance), area });
        if self.known.len() < MAX_GLYPHS {
            self.known.insert((c, font), glyph.clone());
        }
        glyph
    }
}

pub struct Placed {
    pub glyph: Rc<Glyph>,
    pub at: Point,
    pub height: f64,
    /// Relative to the height.
    pub width: f64,
    /// Horizontal shift per height.
    pub slant: f64,
    pub color: Option<TextColor>,
}

/// A line under, over or through the text, or in a fraction.
pub struct Rule {
    pub from: Point,
    pub to: Point,
    pub color: Option<TextColor>,
}

#[derive(Default)]
pub struct Laid {
    pub glyphs: Vec<Placed>,
    pub rules: Vec<Rule>,
    pub width: f64,
}

struct Line {
    glyphs: Vec<Placed>,
    rules: Vec<Rule>,
    width: f64,
    height: f64,
    align: Option<char>,
    /// Belongs into the next column.
    next_column: bool,
}

impl Line {
    fn new(align: Option<char>) -> Line {
        Line { glyphs: vec![], rules: vec![], width: 0.0, height: 0.0, align, next_column: false }
    }
    fn place(&mut self, glyphs: &mut Glyphs, c: char, f: &Format, height: f64, x: f64, y: f64) -> f64 {
        let glyph = glyphs.get(c, f.font);
        let advance = glyph.advance * height * f.width * f.tracking;
        self.glyphs.push(Placed { glyph, at: [x, y], height, width: f.width, slant: f.oblique.to_radians().tan(), color: f.color });
        x + advance
    }
    /// Moves what starts at `x` or later into a new line.
    fn split(&mut self, x: f64) -> Line {
        let mut next = Line::new(self.align);
        let at = self.glyphs.iter().position(|g| g.at[0] >= x).unwrap_or(self.glyphs.len());
        next.glyphs = self.glyphs.split_off(at);
        let at = self.rules.iter().position(|r| r.from[0] >= x).unwrap_or(self.rules.len());
        next.rules = self.rules.split_off(at);
        for g in &mut next.glyphs {
            g.at[0] -= x;
        }
        for r in &mut next.rules {
            r.from[0] -= x;
            r.to[0] -= x;
        }
        next.width = self.width - x;
        next.height = next.glyphs.iter().map(|g| g.height).fold(0.0, f64::max);
        self.width = x;
        next
    }
}

pub struct Paragraphs<'a> {
    pub height: f64,
    /// 0: lines are never wrapped.
    pub width: f64,
    /// 1 to 9, or 0: starts on the base line
    pub attachment: i64,
    pub spacing: f64,
    pub columns: Option<&'a Columns>,
}

/// Places the lines of a long text next to each other.
#[derive(Clone, Debug, Default)]
pub struct Columns {
    pub count: usize,
    pub gutter: f64,
    /// Of each column. The last one also holds for those after it.
    pub heights: Vec<f64>,
}

pub fn lay_out(items: &[Item], glyphs: &mut Glyphs, p: &Paragraphs) -> Laid {
    let mut lines = vec![Line::new(None)];
    // Other fonts are not exactly as wide as the original ones.
    let limit = if p.width > 0.0 { p.width * 1.08 } else { f64::INFINITY };
    let mut word = 0.0; // where the current word starts
    for item in items {
        let Some(line) = lines.last_mut() else { break };
        match item {
            Item::Break | Item::NextColumn => {
                let next = Line { next_column: matches!(item, Item::NextColumn), ..Line::new(line.align) };
                lines.push(next);
                word = 0.0;
                continue;
            }
            Item::Align(a) => {
                line.align = Some(*a);
                continue;
            }
            Item::Char(c, f) => {
                let height = p.height * f.height;
                let x = line.width;
                let end = line.place(glyphs, *c, f, height, x, 0.0);
                for (on, y) in [(f.underline, -0.2), (f.overline, 1.2), (f.strike, 0.5)] {
                    if on {
                        line.rules.push(Rule { from: [x, y * height], to: [end, y * height], color: f.color });
                    }
                }
                line.width = end;
                line.height = line.height.max(height);
                if *c == ' ' {
                    word = end;
                    continue; // a space may stick out
                }
            }
            Item::Stack(above, below, ruled, f) => {
                let height = p.height * f.height;
                let small = height * 0.65;
                let start = line.width + height * 0.1;
                let (mut top, mut bottom) = (start, start);
                for c in above.chars() {
                    top = line.place(glyphs, c, f, small, top, height * 0.6);
                }
                for c in below.chars() {
                    bottom = line.place(glyphs, c, f, small, bottom, -height * 0.25);
                }
                let end = top.max(bottom);
                if *ruled {
                    line.rules.push(Rule { from: [start, height * 0.5], to: [end, height * 0.5], color: f.color });
                }
                line.width = end + height * 0.1;
                line.height = line.height.max(height);
            }
        }
        if line.width > limit && word > 0.0 {
            let next = line.split(word);
            lines.push(next);
            word = 0.0;
        }
    }

    let widest = lines.iter().map(|l| l.width).fold(0.0, f64::max);
    let box_width = if p.width > 0.0 { p.width } else { widest };
    let column = if p.attachment == 0 { 0 } else { (p.attachment - 1).rem_euclid(3) };
    let columns = p.columns.filter(|c| c.count > 1 && p.width > 0.0 && p.attachment != 0);
    let all = columns.map_or(box_width, |c| c.count as f64 * (box_width + c.gutter) - c.gutter);
    let mut left = -all * column as f64 / 2.0;
    let mut y = 0.0;
    let (mut place, mut lowest) = (0, 0.0f64); // the column, and the end of the longest one
    let mut result = Laid { width: widest, ..Laid::default() };
    for (i, line) in lines.iter_mut().enumerate() {
        let height = if line.height > 0.0 { line.height } else { p.height };
        if p.attachment != 0 {
            let step = height * p.spacing * 5.0 / 3.0;
            let is_full = |c: &&Columns| {
                let room = c.heights.get(place).or(c.heights.last()).copied().unwrap_or(0.0);
                line.next_column || (room > 0.0 && y < 0.0 && step - y > room + height * 0.5)
            };
            if columns.filter(is_full).is_some_and(|c| place + 1 < c.count) {
                place += 1;
                left += box_width + columns.map_or(0.0, |c| c.gutter);
                y = -height;
            } else {
                y -= if i == 0 { height } else { step };
            }
            lowest = lowest.min(y);
        }
        let share = match line.align {
            Some('l' | 'j' | 'd') => 0.0,
            Some('c') => 0.5,
            Some('r') => 1.0,
            _ => column as f64 / 2.0,
        };
        let x = left + (box_width - line.width) * share;
        for g in &mut line.glyphs {
            g.at = [g.at[0] + x, g.at[1] + y];
        }
        for r in &mut line.rules {
            r.from = [r.from[0] + x, r.from[1] + y];
            r.to = [r.to[0] + x, r.to[1] + y];
        }
        result.glyphs.append(&mut line.glyphs);
        result.rules.append(&mut line.rules);
    }
    let raise = match p.attachment {
        4..=6 => -lowest / 2.0,
        7..=9 => -lowest,
        _ => 0.0,
    };
    for g in &mut result.glyphs {
        g.at[1] += raise;
    }
    for r in &mut result.rules {
        r.from[1] += raise;
        r.to[1] += raise;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text;

    fn laid(content: &str, width: f64, attachment: i64) -> Laid {
        let font = |c: char, _: Font| Some(Outline { advance: 1.0, contours: if c == ' ' { vec![] } else { vec![vec![[0.0, 0.0], [0.5, 0.0], [0.5, 1.0]]] } });
        let mut glyphs = Glyphs::new(&font);
        let items = text::formatted(content, Format::new(Font::named("txt")), 1.0);
        lay_out(&items, &mut glyphs, &Paragraphs { height: 1.0, width, attachment, spacing: 1.0, columns: None })
    }

    #[test]
    fn long_lines_are_wrapped_between_words() {
        let l = laid("aaa bbb ccccccccccc d", 8.0, 1);
        let starts: Vec<Point> = l.glyphs.iter().filter(|g| g.at[0] == 0.0).map(|g| g.at).collect();
        assert_eq!(starts.len(), 3);
        assert_eq!(starts[0], [0.0, -1.0]);
        assert!((starts[1][1] + 1.0 + 5.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn columns() {
        let font = |_: char, _: Font| Some(Outline { advance: 1.0, contours: vec![] });
        let start = |content: &str, attachment: i64| -> Vec<Point> {
            let items = text::formatted(content, Format::new(Font::named("txt")), 1.0);
            let columns = Columns { count: 3, gutter: 1.0, heights: vec![3.0] };
            let l = lay_out(&items, &mut Glyphs::new(&font), &Paragraphs { height: 1.0, width: 5.0, attachment, spacing: 1.0, columns: Some(&columns) });
            l.glyphs.iter().map(|g| g.at.map(|c| (c * 100.0).round() / 100.0)).collect()
        };
        assert_eq!(start("a\\Pb\\Pc\\Pd\\Pe\\Pf", 1), [[0.0, -1.0], [0.0, -2.67], [6.0, -1.0], [6.0, -2.67], [12.0, -1.0], [12.0, -2.67]]);
        assert_eq!(start("a\\Nb", 1), [[0.0, -1.0], [6.0, -1.0]]);
        assert_eq!(start("a", 3), [[-13.0, -1.0]]); // on the right of the first column
        // The last column takes what doesn't fit.
        assert_eq!(start("a\\Nb\\Nc\\Pd\\Pe", 1)[4], [12.0, -4.33]);
    }

    #[test]
    fn attachment_to_the_middle() {
        let l = laid("ab\\Pabcd", 0.0, 5);
        assert_eq!(l.glyphs[0].at[0], -1.0);
        assert_eq!(l.glyphs[2].at[0], -2.0);
        let (top, bottom) = (l.glyphs[0].at[1] + 1.0, l.glyphs[2].at[1]);
        assert!((top + bottom).abs() < 1e-9);
    }
}

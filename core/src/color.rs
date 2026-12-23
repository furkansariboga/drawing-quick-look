//! Colors: AutoCAD's numbered ones, and what is readable on a light or dark background.

pub type Rgb = [u8; 3];

/// AutoCAD Color Index, 1 to 255.
pub fn aci(index: u8) -> Rgb {
    match index {
        1 => [255, 0, 0],
        2 => [255, 255, 0],
        3 => [0, 255, 0],
        4 => [0, 255, 255],
        5 => [0, 0, 255],
        6 => [255, 0, 255],
        8 => [128, 128, 128],
        9 => [192, 192, 192],
        10..=249 => {
            // 24 hues, 5 brightnesses, each full and pale.
            let hue = f64::from(index / 10 - 1) / 4.0; // 0 to 6
            let value = [255.0, 165.0, 127.0, 76.0, 38.0][usize::from(index % 10 / 2)];
            let low = if index % 2 == 1 { 0.5 } else { 0.0 };
            [0.0, 4.0, 2.0].map(|offset| {
                let c = (((hue + offset) % 6.0 - 3.0f64).abs() - 1.0).clamp(0.0, 1.0);
                (value * (low + (1.0 - low) * c)) as u8
            })
        }
        250 => [51, 51, 51],
        251 => [80, 80, 80],
        252 => [105, 105, 105],
        253 => [130, 130, 130],
        254 => [190, 190, 190],
        _ => [255, 255, 255],
    }
}

pub const LIGHT_BACKGROUND: Rgb = [250, 250, 251];
pub const DARK_BACKGROUND: Rgb = [38, 40, 44];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Paint {
    /// Black on light, white on dark: color 7.
    Foreground,
    /// The edges of shaded faces.
    Edge,
    /// Faces without a color of their own.
    Material,
    /// Lines and text: changed as far as needed to be readable.
    Line(Rgb),
    /// Areas: shown as they are.
    Fill(Rgb),
    /// Shaded faces: a little paler, so that light and shadow can be seen.
    Face(Rgb),
}

fn linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
fn encoded(c: f64) -> u8 {
    let c = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (c.clamp(0.0, 1.0) * 255.0).round() as u8
}
fn luminance(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
/// As the web's accessibility rules define it.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a.map(linear)) + 0.05, luminance(b.map(linear)) + 0.05);
    a.max(b) / a.min(b)
}

const MIN_CONTRAST: f64 = 2.6;

fn readable(color: Rgb, dark: bool) -> Rgb {
    let background = if dark { DARK_BACKGROUND } else { LIGHT_BACKGROUND };
    if contrast(color, background) >= MIN_CONTRAST {
        return color;
    }
    let (lo, hi) = (color.iter().min().unwrap_or(&0), color.iter().max().unwrap_or(&0));
    if hi - lo < 12 {
        return color.map(|c| 255 - c); // white on white means black on white
    }
    let c = color.map(linear);
    let base = luminance(background.map(linear)) + 0.05;
    let now = luminance(c);
    if dark {
        let wanted = base * MIN_CONTRAST - 0.05;
        let t = (wanted - now) / (1.0 - now);
        c.map(|c| encoded(c + (1.0 - c) * t))
    } else {
        let wanted = base / MIN_CONTRAST - 0.05;
        c.map(|c| encoded(c * wanted / now))
    }
}

pub fn shown(paint: Paint, dark: bool) -> Rgb {
    match paint {
        Paint::Foreground if dark => [240, 240, 242],
        Paint::Foreground => [20, 20, 24],
        Paint::Edge if dark => [12, 13, 16],
        Paint::Edge => [40, 42, 48],
        Paint::Material => [172, 182, 194],
        Paint::Line(c) => readable(c, dark),
        Paint::Fill(c) => c,
        Paint::Face(c) => c.map(|c| (f32::from(c) * 0.7 + 66.0) as u8),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_colors() {
        assert_eq!([10, 11, 12, 14, 16].map(aci), [[255, 0, 0], [255, 127, 127], [165, 0, 0], [127, 0, 0], [76, 0, 0]]);
        assert_eq!([50, 90, 130, 170, 210].map(aci), [[255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]]);
        assert_eq!(aci(30), [255, 127, 0]);
    }

    #[test]
    fn everything_is_readable_on_both_backgrounds() {
        for dark in [false, true] {
            let background = if dark { DARK_BACKGROUND } else { LIGHT_BACKGROUND };
            for i in 1..=255 {
                let c = shown(Paint::Line(aci(i)), dark);
                assert!(contrast(c, background) > 2.4, "{i} {:?} {c:?}", aci(i));
            }
            assert!(contrast(shown(Paint::Foreground, dark), background) > 10.0);
        }
    }
}

//! A frame owns all text and geometry. A renderer never has to borrow the
//! game's model or run business logic. Colours are straight alpha 0xAARRGGBB.
use alloc::{string::String, vec::Vec};

pub type Color = u32;
pub type Point = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect(pub i32, pub i32, pub i32, pub i32);

pub enum Draw {
    Fill(Rect, Color, Color),
    Path {
        points: Vec<Point>,
        color: Color,
        width: f32,
        closed: bool,
    },
    Text {
        at: Point,
        size: f32,
        color: Color,
        text: String,
    },
}

#[derive(Default)]
pub struct Canvas {
    pub commands: Vec<Draw>,
    pub hits: crate::pointer::HitMap,
}

#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Full-width CJK cells and half-width western text. A small safety margin
/// avoids running into the next field for wide letters and percentage signs.
fn units(c: char) -> usize {
    match c {
        'W' | 'M' | '@' | '%' => 10,
        ' ' | '.' | ',' | ':' | 'i' | 'l' | '!' | '|' => 4,
        _ if c.is_ascii() => 6,
        _ => 10,
    }
}

impl Canvas {
    pub fn fill(&mut self, rect: Rect, color: Color) {
        self.gradient(rect, color, color);
    }
    pub fn gradient(&mut self, rect: Rect, left: Color, right: Color) {
        if rect.2 > 0 && rect.3 > 0 {
            self.commands.push(Draw::Fill(rect, left, right));
        }
    }
    pub fn line(&mut self, a: Point, b: Point, color: Color, width: f32) {
        self.path(&[a, b], color, width, false);
    }
    /// Width zero fills a simple polygon, positive widths stroke the path.
    pub fn path(&mut self, points: &[Point], color: Color, width: f32, closed: bool) {
        if points.len() >= if width > 0. { 2 } else { 3 } {
            self.commands.push(Draw::Path {
                points: points.to_vec(),
                color,
                width,
                closed,
            });
        }
    }
    pub fn border(&mut self, Rect(x, y, w, h): Rect, color: Color, width: f32) {
        self.path(
            &[
                [x as f32, y as f32],
                [(x + w) as f32, y as f32],
                [(x + w) as f32, (y + h) as f32],
                [x as f32, (y + h) as f32],
            ],
            color,
            width,
            true,
        );
    }
    /// Fit one line into a column, reducing size slightly before truncating at
    /// a character boundary. Widths are in logical pixels.
    pub fn label(
        &mut self,
        Rect(x, y, w, h): Rect,
        size: i32,
        color: Color,
        align: Align,
        value: &str,
    ) {
        if w <= 0 || h <= 0 || value.is_empty() {
            return;
        }
        let value = value.lines().next().unwrap_or_default();
        let n = value.chars().map(units).sum::<usize>() as f32 / 10.;
        let max = w as f32;
        let size = (size.min(h) as f32)
            .min(max / n.max(1.))
            .max((size.min(h) as f32) * 0.82);
        let mut width = n * size;
        let text = if width <= max + 0.1 {
            String::from(value)
        } else {
            width = size;
            let mut short = String::new();
            for c in value.chars() {
                let advance = units(c) as f32 * size / 10.;
                if width + advance > max {
                    break;
                }
                short.push(c);
                width += advance;
            }
            short.push('…');
            short
        };
        let x = x as f32
            + match align {
                Align::Left => 0.,
                Align::Center => (max - width) * 0.5,
                Align::Right => max - width,
            };
        self.commands.push(Draw::Text {
            at: [x, y as f32 + (h as f32 - size) * 0.5],
            size,
            color,
            text,
        });
    }
    /// Break prose into lines without splitting UTF-8, respecting explicit newlines.
    pub fn lines(value: &str, width: i32, size: i32) -> Vec<&str> {
        let mut lines = Vec::new();
        for mut line in value.lines() {
            loop {
                let mut used = 0;
                let mut clause = 0;
                let mut cut = line.len();
                for (i, c) in line.char_indices() {
                    let advance = units(c) as i32 * size;
                    if i > 0 && used + advance > width * 10 {
                        cut = if clause != 0 { clause } else { i };
                        let closing = matches!(c, '%' | '。' | '，' | '、' | '！' | '？' | '）');
                        if clause == 0 && (closing || c.is_ascii_digit() || c == '.') {
                            // Keep a signed amount or multiplier together. A value
                            // wider than an entire line still wraps at the width.
                            let prefix = line[..cut].trim_end_matches(|v: char| {
                                v.is_ascii_digit()
                                    || matches!(v, '.' | '%' | '+' | '-' | '−' | '×' | '–' | '（')
                            });
                            if !prefix.is_empty() && prefix.len() < cut {
                                cut = prefix.len();
                            } else if closing
                                && let Some((last, _)) =
                                    prefix.char_indices().next_back().filter(|(n, _)| *n > 0)
                            {
                                cut = last;
                            }
                        }
                        break;
                    }
                    used += advance;
                    if used >= width * 4 && matches!(c, '。' | '，' | '！' | '？' | '、') {
                        clause = i + c.len_utf8();
                    }
                }
                lines.push(line[..cut].trim_end());
                if cut == line.len() {
                    break;
                }
                line = line[cut..].trim_start();
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_text() {
        let mut c = Canvas::default();
        c.label(
            Rect(50, 20, 60, 21),
            20,
            0xff112233,
            Align::Right,
            "耐性与武器描述",
        );
        let Draw::Text { at, text, .. } = &c.commands[0] else {
            panic!()
        };
        assert!(at[0] >= 50.);
        assert_eq!(text, "耐性…");
        assert_eq!(
            Canvas::lines("炎龙之力\nLv.2", 44, 20),
            ["炎龙", "之力", "Lv.2"]
        );
        assert_eq!(
            Canvas::lines("攻击力提高 12 点，会心率提高 5%。", 258, 17),
            ["攻击力提高 12 点，", "会心率提高 5%。"]
        );
    }
    #[test]
    fn wrap_numeric_values() {
        for (text, tail) in [
            ("翻滚等一次性动作的耐力消耗 −10%。", "−10%。"),
            ("受到的治疗与道具回复量 +10%。", "+10%。"),
            ("正会心的物理伤害倍率变为 1.30。", "1.30。"),
            ("普通回避的无敌时间延长 1 帧（60 帧制）。", "（60 帧制）。"),
        ] {
            assert_eq!(Canvas::lines(text, 258, 17).last(), Some(&tail));
        }
        assert_eq!(Canvas::lines("12345", 12, 10), ["12", "34", "5"]);
    }
}

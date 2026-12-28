//! EFL block-local curves. GU AFB2BC / AF7958 read float (minimum, width)
//! pairs. AF938C reads two RGBA endpoints. Use a fixed midpoint sample
//! across keys so scrubbing does not resample random ranges every frame.
use super::{Effect, half, number, word};
use anyhow::{Context, Result, ensure};

#[derive(Default)]
pub(super) struct Curve<const N: usize> {
    points: Vec<(u32, [f32; N])>,
    flags: u32,
}

pub(super) fn range(b: &[u8], at: usize) -> f32 {
    number(b, at) + 0.5 * number(b, at + 4)
}

pub(super) fn rgba(b: &[u8], constant: bool) -> [f32; 4] {
    std::array::from_fn(|i| {
        let first = f32::from(b[i]);
        if constant {
            first
        } else {
            (first + f32::from(b[i + 4])) * 0.5
        }
    })
}

impl<const N: usize> Curve<N> {
    fn parse(
        block: &[u8],
        offset: usize,
        stride: usize,
        value: impl Fn(&[u8], u32) -> [f32; N],
    ) -> Result<Self> {
        if offset == 0 {
            return Ok(Self::default());
        }
        let tail = block.get(offset..).context("bad curve offset")?;
        ensure!(tail.len() >= 4, "short curve");
        let flags = word(tail, 0);
        let count = usize::from(tail[0]);
        ensure!(count != 0, "empty curve");
        let rows = tail
            .get(4..4 + count * stride)
            .context("short curve records")?;
        let mut points = Vec::with_capacity(count);
        for row in rows.chunks_exact(stride) {
            let frame = word(row, 0);
            ensure!(
                points.last().is_none_or(|&(last, _)| last <= frame),
                "unordered curve"
            );
            let v = value(&row[4..], flags);
            ensure!(v.iter().all(|x| x.is_finite()), "non-finite curve");
            points.push((frame, v));
        }
        Ok(Self { points, flags })
    }

    pub(super) fn floats(block: &[u8], offset: usize) -> Result<Self> {
        Self::parse(block, offset, 4 + N * 8, |b, _| {
            std::array::from_fn(|i| range(b, 8 * i))
        })
    }

    pub(super) fn field(block: &[u8], at: usize, min: usize, effect: &mut Effect) -> Self {
        Self::offset(block, usize::from(half(block, at)), min, effect)
    }

    pub(super) fn offset(block: &[u8], offset: usize, min: usize, effect: &mut Effect) -> Self {
        if offset != 0 && offset < min {
            effect.warn("Ignored curve pointing into a fixed EFL record");
            return Self::default();
        }
        let curve = Self::floats(block, offset).unwrap_or_else(|e| {
            effect.warn(&format!("Ignored EFL curve at +{offset}: {e}"));
            Self::default()
        });
        if matches!((curve.flags >> 27) & 7, 1 | 2) {
            effect.warn("Nonlinear EFL curves approximated with linear interpolation");
        }
        curve
    }

    pub(super) fn active(&self) -> bool {
        !self.points.is_empty()
    }

    pub(super) fn stepped(&self) -> bool {
        (self.flags >> 27) & 7 == 3
    }

    pub(super) fn end(&self) -> u32 {
        self.points.last().map_or(0, |p| p.0)
    }

    pub(super) fn period(&self) -> u32 {
        if self.flags & 0xc000_0000 == 0x4000_0000 {
            self.points.first().map_or(0, |p| self.end() - p.0)
        } else {
            0
        }
    }

    pub(super) fn linear_span(&self) -> bool {
        matches!(self.points.as_slice(), [(0, _), _]) && self.flags >> 27 == 0
    }

    pub(super) fn at(&self, mut frame: u32, fallback: [f32; N]) -> [f32; N] {
        let Some(&(start, first)) = self.points.first() else {
            return fallback;
        };
        let end = self.end();
        if self.flags & 0x8000_0000 != 0 {
            frame = 0; // Sampled once at birth.
        }
        let looping = self.flags & 0x4000_0000 != 0 && end > start;
        if looping {
            frame = start
                + (i64::from(frame) - i64::from(start)).rem_euclid(i64::from(end - start)) as u32;
        }
        if frame <= start {
            return first;
        }
        if frame >= end {
            return self.points.last().unwrap().1;
        }
        // FZ can quantize multiple keys to the same frame. AF938C / AFB2BC
        // take the first exact match, then interpolate from the last duplicate.
        let next = self.points.partition_point(|&(time, _)| time < frame);
        let (b, right) = self.points[next];
        if frame == b {
            return right;
        }
        let (a, left) = self.points[next - 1];
        if self.stepped() {
            return left;
        }
        // For cyclic tracks GU interpolates the closing segment toward key 0.
        let right = if looping && b == end { first } else { right };
        let mut t = (frame - a) as f32 / (b - a) as f32;
        if N == 4 {
            // AF938C uses an unsigned 8.8 interpolation weight for RGBA.
            t = (t * 256.).floor() / 256.;
        }
        std::array::from_fn(|i| (1. - t) * left[i] + t * right[i])
    }
}

impl Curve<4> {
    pub(super) fn color(model: &[u8], min: usize, effect: &mut Effect) -> Self {
        let offset = usize::from(half(model, 66));
        if offset != 0 && offset < min {
            effect.warn("Ignored color curve pointing into fixed EFL fields");
            return Self::default();
        }
        Self::parse(model, offset, 12, |b, flags| rgba(b, flags & 0x200 != 0)).unwrap_or_else(|e| {
            effect.warn(&format!("Ignored EFL color curve: {e}"));
            Self::default()
        })
    }
}

#[derive(Default)]
pub(super) struct Uv {
    curves: [Curve<1>; 2],
    origin: [f32; 2],
    speed: [f32; 2],
    damping: f32,
}

impl Uv {
    pub(super) fn read(model: &[u8], effect: &mut Effect) -> Self {
        let at = usize::from(half(model, 308));
        if at == 0 {
            return Self::default();
        }
        let Some(uv) = model.get(at..at + 64).filter(|_| at >= 320) else {
            effect.warn("Ignored invalid EFL UV block");
            return Self::default();
        };
        // A6B824: these two u32s are relative to the model, not the UV block.
        let curves = std::array::from_fn(|i| {
            let offset = word(uv, 48 + i * 4) as usize;
            if offset != 0 && offset < 320 {
                effect.warn("Ignored invalid EFL UV offset");
                return Curve::default();
            }
            Curve::floats(model, offset).unwrap_or_else(|e| {
                effect.warn(&format!("Ignored EFL UV curve: {e}"));
                Curve::default()
            })
        });
        if word(uv, 56) != 0 || word(uv, 60) != 0 {
            effect.warn("Secondary EFL UV controls approximated by primary offsets");
        }
        Self {
            curves,
            origin: [range(uv, 0), range(uv, 8)],
            speed: [range(uv, 16), range(uv, 24)],
            damping: number(uv, 32),
        }
    }

    pub(super) fn steps(&self) -> [bool; 2] {
        self.curves.each_ref().map(Curve::stepped)
    }

    pub(super) fn periods(&self) -> [u32; 2] {
        self.curves.each_ref().map(Curve::period)
    }

    pub(super) fn end(&self) -> u32 {
        if self.damping != 1. && self.speed != [0.; 2] {
            return u32::MAX;
        }
        self.curves[0].end().max(self.curves[1].end())
    }

    pub(super) fn sample(&mut self, frame: u32) -> [f32; 2] {
        if self.damping == 1. {
            return std::array::from_fn(|i| {
                self.curves[i].at(frame, [self.origin[i] + frame as f32 * self.speed[i]])[0]
            });
        }
        let result = std::array::from_fn(|i| self.curves[i].at(frame, [self.origin[i]])[0]);
        for i in 0..2 {
            self.origin[i] += self.speed[i];
            self.speed[i] *= self.damping;
        }
        result
    }
}

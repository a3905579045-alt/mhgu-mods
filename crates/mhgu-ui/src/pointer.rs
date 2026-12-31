//! The same logical rectangles drive rendering and pointer input. A frame
//! owns its targets; no widget or game pointers survive a redraw.
use crate::canvas::{Point, Rect};
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// Focus on motion, confirm on click.
    Row(usize),
    /// Change focus without confirming the selected offer.
    Select(usize),
    Tab(usize),
    Button(u32),
    Choice(bool),
    Secondary(usize),
}

#[derive(Default)]
pub struct HitMap(Vec<(Rect, Target)>);

impl HitMap {
    pub fn add(&mut self, rect: Rect, target: Target) {
        #[cfg(all(target_arch = "arm", target_endian = "little"))]
        if !mhgu_sdk::mouse::available() {
            return;
        }
        self.0.push((rect, target));
    }

    /// Discard everything behind a modal, including the tab bar.
    pub fn modal(&mut self) {
        self.0.clear();
    }

    pub fn at(&self, [x, y]: Point) -> Option<Target> {
        self.0.iter().rev().find_map(|&(Rect(l, t, w, h), target)| {
            (x >= l as f32 && x < (l + w) as f32 && y >= t as f32 && y < (t + h) as f32)
                .then_some(target)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Hover(Target),
    Click(Target),
    Back,
    Wheel(i8, Option<Target>),
}

/// Fit the 1280x720 design into the display, with the same margins in
/// both directions. The host reports pointer positions in HUD units.
#[derive(Clone, Copy)]
pub struct Viewport {
    pub scale: f32,
    pub origin: Point,
}
impl Viewport {
    pub fn fit(width: f32, height: f32) -> Self {
        let scale = (width / 1280.).min(height / 720.);
        Self {
            scale,
            origin: [(width - 1280. * scale) * 0.5, (height - 720. * scale) * 0.5],
        }
    }

    pub fn from_hud(self, [x, y]: Point) -> Point {
        // MHGURecomp's default Center HUD already maps the centred 16:9
        // span to 0..1280, even on ultrawide screens. Taller displays
        // report y along the full picture, including our vertical margins.
        [x, y + (y / 360. - 1.) * self.origin[1] / self.scale]
    }
}

#[derive(Default)]
pub struct Pointer {
    last: Option<(Point, u32)>,
    hover: Option<Target>,
}

impl Pointer {
    /// Blank the first sample on entry/re-entry so the button that opened
    /// a menu (or a drag from another window) cannot confirm an item.
    pub fn update(
        &mut self,
        hits: &HitMap,
        sample: Option<(Point, u32, i8)>,
        pad: bool,
    ) -> Option<Event> {
        let Some((position, buttons, wheel)) = sample else {
            self.last = None;
            self.hover = None;
            return None;
        };
        let (previous, held) = self.last.replace((position, buttons))?;
        let pressed = buttons & !held;
        if pad || buttons != 0 || wheel != 0 {
            self.hover = None;
            if pad {
                return None;
            }
            if pressed & 4 != 0 {
                return Some(Event::Back);
            }
            if pressed & 1 != 0 {
                return hits.at(position).map(Event::Click);
            }
            return (wheel != 0).then(|| Event::Wheel(wheel, hits.at(position)));
        }
        if position == previous {
            return None;
        }
        let hit = hits.at(position);
        if hit == self.hover {
            return None;
        }
        self.hover = hit;
        match hit? {
            target @ (Target::Row(_) | Target::Choice(_) | Target::Secondary(_)) => {
                Some(Event::Hover(target))
            }
            _ => None,
        }
    }
}

/// One game-thread session for an entire menu stack. Dropping it returns
/// the mouse to the host, including when a scene is destroyed without Back.
#[cfg(all(target_arch = "arm", target_endian = "little"))]
pub struct Mouse {
    host: mhgu_sdk::mouse::FreePointer,
    pointer: Pointer,
}

#[cfg(all(target_arch = "arm", target_endian = "little"))]
impl Mouse {
    pub fn open() -> Option<Self> {
        Some(Self {
            host: mhgu_sdk::mouse::acquire()?,
            pointer: Pointer::default(),
        })
    }

    /// Last game-thread sample in design coordinates. This never polls the host.
    pub fn last(&self) -> Option<(Point, u32)> {
        self.pointer.last
    }

    pub fn poll(&mut self, hits: &HitMap, viewport: Viewport, pad: bool) -> Option<Event> {
        let sample = self
            .host
            .sample()
            .map(|s| (viewport.from_hud([s.x, s.y]), s.buttons, s.wheel));
        self.pointer.update(hits, sample, pad)
    }
}

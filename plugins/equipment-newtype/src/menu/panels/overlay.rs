//! Publish immutable GU-thread frames to Forge. Never call an engine service
//! from the ImGui callback, including when changing the viewport or font size.
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use forge::{
    imgui::{self, DrawList},
    sys::imgui::{ImDrawFlags, ImGuiTreeNodeFlags, ImVec2},
};
use mhgu_sdk::sync::Shared;
use mhgu_ui::{
    canvas::{Canvas, Draw, Rect},
    pointer::{Event, Mouse, Viewport},
};

static MOUSE: Shared<Option<Mouse>> = Shared::new(None);
static VIEWPORT: Shared<Viewport> = Shared::new(Viewport {
    scale: 1.,
    origin: [0., 0.],
});
static READY: AtomicBool = AtomicBool::new(false);
static FRAME: Shared<Option<Arc<Canvas>>> = Shared::new(None);
static IDLE: AtomicU32 = AtomicU32::new(0);
static FREE_CRAFTING: AtomicBool = AtomicBool::new(false);

pub fn free_crafting() -> bool {
    FREE_CRAFTING.load(Relaxed)
}

pub fn settings() {
    if imgui::tree_node_ex(c"Newtype", ImGuiTreeNodeFlags::Framed) {
        let mut enabled = free_crafting();
        if imgui::checkbox(c"Free crafting", &mut enabled) {
            FREE_CRAFTING.store(enabled, Relaxed);
        }
        imgui::tree_pop();
    }
}

pub fn ready() -> bool {
    READY.load(Relaxed) && crate::font::ready()
}
pub fn show(frame: Canvas) {
    MOUSE.with(|mouse| {
        if mouse.is_none() {
            *mouse = Mouse::open();
        }
    });
    let frame = Arc::new(frame);
    drop(FRAME.with(|f| f.replace(frame)));
    touch();
}
pub fn pointer(pad: bool) -> Option<Event> {
    MOUSE.with(|mouse| {
        let mouse = mouse.as_mut()?;
        let frame = FRAME.with(|slot| slot.clone())?;
        let viewport = VIEWPORT.with(|v| *v);
        mouse.poll(&frame.hits, viewport, pad)
    })
}

pub fn hide() {
    drop(MOUSE.with(Option::take));
    drop(FRAME.with(Option::take));
}
pub fn touch() {
    IDLE.store(0, Relaxed);
}

fn color(c: u32) -> u32 {
    (c & 0xff00ff00) | ((c >> 16) & 255) | ((c & 255) << 16)
}

pub fn draw() {
    if !crate::font::ready() {
        return;
    }
    let size = imgui::get_io().DisplaySize;
    if !(size.x > 0. && size.y > 0.) {
        return;
    }
    READY.store(true, Relaxed);
    // A forced scene teardown can skip the menu's normal close callback.
    // Never let a stale frame cover the next map or a loading screen.
    let frame = if IDLE.load(Relaxed) < 16
        && let Some(menu) = FRAME.with(|frame| frame.clone())
    {
        IDLE.fetch_add(1, Relaxed);
        menu
    } else if let Some(notices) = crate::skills::notices::frame() {
        notices
    } else {
        return;
    };
    let viewport = Viewport::fit(size.x, size.y);
    VIEWPORT.with(|v| *v = viewport);
    let scale = viewport.scale;
    let origin = ImVec2::new(viewport.origin[0], viewport.origin[1]);
    let at = |x: f32, y: f32| ImVec2::new(origin.x + x * scale, origin.y + y * scale);
    let list = DrawList::background();
    let mut path = [ImVec2::default(); 32];
    for cmd in &frame.commands {
        match cmd {
            &Draw::Fill(Rect(x, y, w, h), a, b) => {
                let lo = at(x as f32, y as f32);
                let hi = at((x + w) as f32, (y + h) as f32);
                if a == b {
                    list.add_rect_filled(lo, hi, color(a), 0.);
                } else {
                    list.add_rect_filled_multicolor(lo, hi, color(a), color(b), color(b), color(a));
                }
            }
            Draw::Path {
                points,
                color: c,
                width,
                closed,
            } => {
                let Some(vertices) = path.get_mut(..points.len()) else {
                    continue;
                };
                for (v, [x, y]) in vertices.iter_mut().zip(points) {
                    *v = at(*x, *y);
                }
                if *width > 0. {
                    list.add_polyline(
                        vertices,
                        color(*c),
                        (width * scale).max(0.8),
                        if *closed {
                            ImDrawFlags::Closed
                        } else {
                            ImDrawFlags::None
                        },
                    );
                } else if vertices.len() == 3 {
                    list.add_convex_poly_filled(vertices, color(*c));
                } else {
                    // SAFETY: the local polygon is copied before this call returns.
                    unsafe {
                        forge::sys::imgui::ImDrawList_AddConcavePolyFilled(
                            list.raw(),
                            vertices.as_ptr(),
                            vertices.len() as i32,
                            color(*c),
                        )
                    }
                }
            }
            Draw::Text {
                at: [x, y],
                size,
                color: c,
                text,
            } => {
                let p = at(*x, *y);
                crate::font::draw(
                    &list,
                    ImVec2::new(p.x + scale, p.y + 1.5 * scale),
                    size * scale,
                    0xb0000000,
                    text,
                );
                crate::font::draw(&list, p, size * scale, color(*c), text);
            }
        }
    }
}

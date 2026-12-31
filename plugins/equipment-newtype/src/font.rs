//! Newtype's private face in Forge's shared ImGui atlas. See fonts/generate.py.
//! Registration belongs to ImGui initialization, never to a draw call.
use core::{
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
use forge::{
    imgui::DrawList,
    sys::imgui::{
        ImDrawList_AddText_FontPtr, ImFont, ImFontAtlas_AddFontFromMemoryTTF,
        ImFontConfig_ImFontConfig, ImFontConfig_destroy, ImGuiContext, ImGuiMemAllocFunc,
        ImGuiMemFreeFunc, ImVec2, igGetIO_Nil,
    },
};

static DATA: &[u8] = include_bytes!("../fonts/NewtypeSansSC-Medium.otf");
static FONT: AtomicPtr<ImFont> = AtomicPtr::new(ptr::null_mut());

pub fn ready() -> bool {
    !FONT.load(Ordering::Acquire).is_null()
}

// Forge 1.5 exposes an init callback but no Rust attribute for it. Its cimgui
// exports already use the host context and allocator on both Switch and Recomp.
#[unsafe(export_name = "forge_onImGuiInit")]
pub extern "C" fn init(
    _context: *mut ImGuiContext,
    _alloc: ImGuiMemAllocFunc,
    _free: ImGuiMemFreeFunc,
) {
    // Drop the old handle even if reinitializing the overlay fails.
    FONT.store(ptr::null_mut(), Ordering::Release);
    // SAFETY: Forge calls this with a current context before rendering. Only
    // access IO here, without retaining a borrow across a call into the host.
    unsafe {
        let io = igGetIO_Nil();
        if io.is_null() || (*io).Fonts.is_null() {
            return;
        }
        let atlas = (*io).Fonts;
        // Recomp mirrors objects constructed by cimgui. A stack-allocated
        // config would not be a valid host object across that bridge.
        let config = ImFontConfig_ImFontConfig();
        if config.is_null() {
            return;
        }
        // The NRO owns these read-only bytes for the lifetime of the atlas.
        // Never let the host free plugin memory. ImGui copies the config and
        // bakes glyphs on demand at the sizes supplied by the canvas.
        (*config).FontDataOwnedByAtlas = false;
        let font = ImFontAtlas_AddFontFromMemoryTTF(
            atlas,
            DATA.as_ptr().cast_mut().cast(),
            DATA.len() as i32,
            20.0,
            config,
            ptr::null(),
        );
        ImFontConfig_destroy(config);
        FONT.store(font, Ordering::Release);
    }
}

/// Give content windows the same CJK face as the underlying equipment menu.
pub fn with_font<R>(size: f32, render: impl FnOnce() -> R) -> R {
    // Called inside a live Forge frame after ready() has been checked.
    unsafe { forge::sys::imgui::igPushFont(FONT.load(Ordering::Acquire), size) };
    let result = render();
    forge::imgui::pop_font();
    result
}

/// One UTF-8 run at its top-left pixel position, in ImGui's packed colour.
pub fn draw(list: &DrawList, pos: ImVec2, size: f32, color: u32, text: &str) {
    if text.is_empty() || color >> 24 == 0 || size <= 0.0 {
        return;
    }
    let bytes = text.as_bytes().as_ptr_range();
    // SAFETY: the draw list and font belong to this ImGui context.
    // AddText consumes [begin, end) synchronously, without a trailing NUL.
    unsafe {
        ImDrawList_AddText_FontPtr(
            list.raw(),
            FONT.load(Ordering::Acquire),
            size,
            pos,
            color,
            bytes.start.cast(),
            bytes.end.cast(),
            0.0,
            ptr::null(),
        );
    }
}

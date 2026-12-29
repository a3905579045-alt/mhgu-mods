//! Optional Forge mouse extensions. Call on the game thread only.
//! Missing imports are null on retail Forge. Never make a direct call to one.
type Read = unsafe extern "C" fn(*mut f32, *mut f32, *mut u32) -> bool;
type Free = unsafe extern "C" fn(bool);
type Movement = unsafe extern "C" fn(*mut f32, *mut f32);
type Key = unsafe extern "C" fn(*mut u8, u32) -> bool;

unsafe extern "C" {
    #[linkage = "extern_weak"]
    static forge_input_getMouse: Option<Read>;
    #[linkage = "extern_weak"]
    static forge_input_setMouseFree: Option<Free>;
    #[linkage = "extern_weak"]
    static forge_input_getMouseMove: Option<Movement>;
    #[linkage = "extern_weak"]
    static forge_input_getKeyPressed: Option<Key>;
}

pub const LEFT: u32 = 1;
pub const MIDDLE: u32 = 2;
pub const RIGHT: u32 = 4;

#[derive(Clone, Copy, Default)]
pub struct Sample {
    /// Coordinates in the host's 1280 x 720 HUD space.
    pub x: f32,
    pub y: f32,
    /// Held buttons, including short presses since the preceding host frame.
    pub buttons: u32,
    /// -1 for wheel up, 1 for down, 0 if absent or unsupported.
    pub wheel: i8,
}

fn functions() -> Option<(Read, Free)> {
    // SAFETY: the loader resolves these optional functions once before entry.
    unsafe { Some((forge_input_getMouse?, forge_input_setMouseFree?)) }
}

pub fn available() -> bool {
    functions().is_some()
}

/// Release camera capture while the active menu owns the pointer. Keep this
/// guard for the entire session, not one per frame or per nested panel.
#[must_use]
pub struct FreePointer {
    read: Read,
    free: Free,
}

pub fn acquire() -> Option<FreePointer> {
    let (read, free) = functions()?;
    unsafe { free(true) };
    Some(FreePointer { read, free })
}

impl Drop for FreePointer {
    fn drop(&mut self) {
        unsafe { (self.free)(false) };
    }
}

impl FreePointer {
    /// None while captured, outside the game picture or covered by Forge.
    pub fn sample(&self) -> Option<Sample> {
        let mut s = Sample::default();
        if !unsafe { (self.read)(&mut s.x, &mut s.y, &mut s.buttons) } {
            return None;
        }
        let mut key = [0; 16];
        if let Some(read) = unsafe { forge_input_getKeyPressed }
            && unsafe { read(key.as_mut_ptr(), key.len() as u32) }
        {
            s.wheel = match key.split(|&b| b == 0).next()? {
                b"Wheel Up" => -1,
                b"Wheel Down" => 1,
                _ => 0,
            };
        }
        Some(s)
    }
}

/// Relative motion since the last host frame, including captured movement.
pub fn movement() -> Option<[f32; 2]> {
    let read = unsafe { forge_input_getMouseMove }?;
    let (mut x, mut y) = (0., 0.);
    unsafe { read(&mut x, &mut y) };
    Some([x, y])
}

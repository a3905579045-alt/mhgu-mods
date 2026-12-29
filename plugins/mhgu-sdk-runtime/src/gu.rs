pub(crate) unsafe fn read<T: Copy>(p: u32, offset: u32) -> T {
    unsafe { ((p + offset) as *const T).read_unaligned() }
}
pub(crate) unsafe fn set<T>(p: u32, offset: u32, value: T) {
    unsafe { ((p + offset) as *mut T).write_unaligned(value) }
}
// The GU calls below take ARM words and use the normal game calling convention.
macro_rules! gu {
    ($off:expr, $($arg:expr),+) => {{
        let f: unsafe extern "C" fn($(gu!(@word $arg)),+) -> u32 =
            core::mem::transmute(forge::mem::text_addr() + $off);
        f($($arg),+)
    }};
    (@word $arg:expr) => {u32};
}

pub(crate) use gu;

// Replace two ARM words. The bridge replays the displaced instructions
// or calls their target before returning to the continuation in GU.
pub(crate) fn inline(base: u32, offset: u32, detour: unsafe extern "C" fn()) {
    unsafe {
        forge::sys::hook::forge_hook_create(
            (base + offset) as _,
            detour as _,
            core::ptr::null_mut(),
        );
    }
}

// AAPCS returns the result in R0 and the continuation address in R1.
pub(crate) fn resume(offset: u32, value: u32) -> u64 {
    (u64::from(forge::mem::text_addr() + offset) << 32) | u64::from(value)
}

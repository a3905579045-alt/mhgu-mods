//! GU 1.4's full-text software keyboard. No hooks or retained GU pointers.
use crate::{
    memory::{entry, singleton},
    service,
};
use alloc::{string::String, vec};
use core::ffi::CStr;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    InvalidText,
}

/// Show the game's keyboard on the game thread. GU's full keyboard accepts
/// up to 26 characters. The system UI owns input until it returns.
/// `Ok(None)` means the player cancelled. Do not hold a shared lock here.
pub fn edit(header: &CStr, initial: &str, limit: u16) -> Result<Option<String>, Error> {
    if !(1..=26).contains(&limit)
        || initial.contains('\0')
        || initial.encode_utf16().count() > usize::from(limit)
    {
        return Err(Error::InvalidText);
    }
    if !service::on_game_thread() || unsafe { singleton(0x18a6320) }.is_none() {
        return Err(Error::Unavailable);
    }
    // 861EFC and 86207C allocate and release both page-aligned buffers
    // through GU's own heap. The temporary object never enters a global slot.
    let mut words = vec![0u32; 806];
    let object = words.as_mut_ptr() as u32;
    unsafe {
        let call =
            |offset| core::mem::transmute::<usize, unsafe extern "C" fn(u32) -> u32>(entry(offset));
        let set = |offset| {
            core::mem::transmute::<usize, unsafe extern "C" fn(u32, u32) -> u32>(entry(offset))
        };
        call(0x861efc)(object);
        let result = (|| {
            if words[794] == 0 || words[795] == 0 || words[798] == 0 || words[799] == 0 {
                return Err(Error::Unavailable);
            }
            // Same preset, prediction, mode and character count as 55F238
            // case 0. 862158 copies KeyboardConfig and sets the initial UTF-16.
            let settings = object + 24;
            set(0x861ec4)(settings, 2);
            set(0x861ed8)(settings, 1);
            set(0x861ecc)(settings, 0);
            set(0x13f00f4)(settings + 4, header.as_ptr() as u32);
            set(0x861ef0)(settings, 0);
            set(0x861ee4)(settings, limit.into());
            let start = (object + 1120) as *mut u16;
            for (i, ch) in initial.encode_utf16().chain([0]).enumerate() {
                start.add(i).write(ch);
            }
            words[531] = initial.len() as u32;
            call(0x862158)(object);
            match words[4] {
                2 => Ok(None),
                1 => {
                    // GU requests UTF-8. Never scan beyond the returned buffer.
                    let data =
                        core::slice::from_raw_parts(words[798] as *const u8, words[799] as usize);
                    let s = CStr::from_bytes_until_nul(data)
                        .ok()
                        .and_then(|s| s.to_str().ok())
                        .filter(|s| s.encode_utf16().count() <= usize::from(limit))
                        .ok_or(Error::InvalidText)?;
                    Ok(Some(String::from(s)))
                }
                _ => Err(Error::Unavailable),
            }
        })();
        call(0x86207c)(object);
        result
    }
}

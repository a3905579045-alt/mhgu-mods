//! GU 1.4's full-screen and inline software keyboards.
use crate::{
    memory::{Field, Object, entry, singleton},
    service,
};
use alloc::{string::String, vec};
use core::ffi::CStr;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Unavailable,
    InvalidText,
}

fn validate(initial: &str, limit: u16) -> Result<(), Error> {
    if !(1..=26).contains(&limit)
        || initial.contains('\0')
        || initial.encode_utf16().count() > usize::from(limit)
    {
        return Err(Error::InvalidText);
    }
    if !service::on_game_thread() {
        return Err(Error::Unavailable);
    }
    Ok(())
}

unsafe fn call(offset: u32, object: u32) {
    let f: unsafe extern "C" fn(u32) = unsafe { core::mem::transmute(entry(offset)) };
    unsafe { f(object) }
}

// 55F238 case 0. Each setter updates both KeyboardConfig and AppearArg.
unsafe fn configure(settings: u32, initial: &str, limit: u16) {
    unsafe {
        let set =
            |offset| core::mem::transmute::<usize, unsafe extern "C" fn(u32, u32)>(entry(offset));
        set(0x861ec4)(settings, 2);
        set(0x861ed8)(settings, 1);
        set(0x861ecc)(settings, 0);
        set(0x861ef0)(settings, 0);
        set(0x861ee4)(settings, limit.into());
        let start = (settings + 1096) as *mut u16;
        for (i, ch) in initial.encode_utf16().chain([0]).enumerate() {
            start.add(i).write(ch);
        }
        ((settings + 2100) as *mut u32).write(initial.len() as u32);
    }
}

/// Show the game's keyboard on the game thread. GU's full keyboard accepts
/// up to 26 characters. The system UI owns input until it returns.
/// `Ok(None)` means the player cancelled. Do not hold a shared lock here.
pub fn edit(header: &CStr, initial: &str, limit: u16) -> Result<Option<String>, Error> {
    validate(initial, limit)?;
    if unsafe { singleton(0x18a6320) }.is_none() {
        return Err(Error::Unavailable);
    }
    // 861EFC and 86207C allocate and release both page-aligned buffers
    // through GU's own heap. The temporary object never enters a global slot.
    let mut words = vec![0u32; 806];
    let object = words.as_mut_ptr() as u32;
    unsafe {
        call(0x861efc, object);
        let result = (|| {
            if words[794] == 0 || words[795] == 0 || words[798] == 0 || words[799] == 0 {
                return Err(Error::Unavailable);
            }
            configure(object + 24, initial, limit);
            let title: unsafe extern "C" fn(u32, *const core::ffi::c_char) =
                core::mem::transmute(entry(0x13f00f4));
            title(object + 28, header.as_ptr());
            call(0x862158, object);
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
        call(0x86207c, object);
        result
    }
}

const DRIVER: u32 = 0x191f6f8;
// 862570 increments this after closing, resetting it on reinitialization.
const CLOSED_COUNT: Field<u32> = Field::at(11968);
const PHASE: Field<u32> = Field::at(11976);
const CALLBACK: Field<u32> = Field::at(11984);
const EVENT: Field<u32> = Field::at(13996);

/// One game-thread text entry. GU owns Calc and the UTF-8 callbacks. The
/// caller draws the text and drops the entry on completion or forced exit.
#[must_use]
pub struct Inline {
    driver: u32,
    closed_count: u32,
    text: String,
    limit: u16,
}

pub enum Update {
    Idle,
    Changed,
    Submitted,
    Cancelled,
}

impl Inline {
    pub fn open(initial: &str, limit: u16) -> Result<Self, Error> {
        validate(initial, limit)?;
        let driver = unsafe { singleton(DRIVER) }.ok_or(Error::Unavailable)?;
        // Ready, hidden, and no pending reappearance or client callback.
        if driver.get(PHASE) != 3
            || driver.get(Field::<u32>::at(36)) != 1
            || driver.get(Field::<u8>::at(11982)) != 0
            || driver.get(CALLBACK) != 0
        {
            return Err(Error::Unavailable);
        }
        let object = driver.addr();
        unsafe {
            call(0x863924, object); // reset the previous reply
            driver.set(Field::at(16), 0u32);
            // Construct fresh settings, including an empty user dictionary.
            call(0x861ddc, object + 14024);
            configure(object + 14024, initial, limit);
            call(0x863978, object); // ready -> requested, driven by 862570
        }
        Ok(Self {
            driver: object,
            closed_count: driver.get(CLOSED_COUNT),
            text: initial.into(),
            limit,
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    fn current(&self) -> Option<Object<'_>> {
        if !service::on_game_thread() {
            return None;
        }
        unsafe { singleton(DRIVER) }.filter(|d| {
            d.addr() == self.driver
                && d.get(CALLBACK) == 0
                && (d.get(CLOSED_COUNT) == self.closed_count
                    || (d.get(PHASE) == 3
                        && d.get(CLOSED_COUNT) == self.closed_count.wrapping_add(1)))
        })
    }

    pub fn poll(&mut self) -> Result<Update, Error> {
        let d = self.current().ok_or(Error::Unavailable)?;
        let event = d.get(EVENT);
        let active = matches!(d.get(PHASE), 4..=8);
        match event {
            2 => return Ok(Update::Cancelled),
            1 => {}
            0 if active => return Ok(Update::Idle),
            3 | 4 if active => {}
            _ => return Err(Error::Unavailable),
        }
        // 863A24 / 863AC0 / 863B54 copy a zero-terminated UTF-8 buffer.
        let bytes = unsafe { core::slice::from_raw_parts((d.addr() + 11992) as *const u8, 2001) };
        let text = CStr::from_bytes_until_nul(bytes)
            .ok()
            .and_then(|s| s.to_str().ok())
            .ok_or(Error::InvalidText)?;
        if event == 1 && text.encode_utf16().count() > usize::from(self.limit) {
            return Err(Error::InvalidText);
        }
        if event != 1 && text == self.text {
            return Ok(Update::Idle);
        }
        self.text.clear();
        self.text.push_str(text);
        Ok(if event == 1 {
            Update::Submitted
        } else {
            Update::Changed
        })
    }
}

impl Drop for Inline {
    fn drop(&mut self) {
        if let Some(driver) = self.current()
            && matches!(driver.get(PHASE), 4..=8)
        {
            // Also handles cancellation before the first Appear.
            unsafe { call(0x862d28, driver.addr()) };
        }
    }
}

//! One optional owner of a private equipment view. The SDK treats its files as opaque bytes.
use super::{fs, native::Mount};
use crate::{
    gu::read,
    weapon::{profile, projection, trade},
};
use alloc::{ffi::CString, format, string::String, vec::Vec};
use core::ffi::{CStr, c_char};
use forge::fs::savedata;
use mhgu_sdk::{
    equipment_session::{self as api, Listener, Sink},
    sync::Shared,
};

struct Owner {
    listener: Listener,
    prefix: String,
    extension: String,
    slot: Option<u32>,
    id: u64,
    phase: u32,
    staged: Option<u32>,
}
static OWNER: Shared<Option<Owner>> = Shared::new(None);

pub(crate) fn registered() -> bool {
    OWNER.with(|o| o.is_some())
}

pub(crate) fn listener() -> Option<Listener> {
    OWNER.with(|o| o.as_ref().filter(|o| o.id != 0).map(|o| o.listener))
}

pub(super) fn notify(event: u32, slot: u8) {
    // Release the old hunter's callbacks while that identity is still valid.
    if event == api::LOAD && listener().is_some() {
        projection::reset();
    }
    let callback = OWNER.with(|owner| {
        let owner = owner.as_mut()?;
        let slot = u32::from(slot);
        if event == api::LOAD {
            // 161184 seeds eight bytes at sGuildCard + 32 + 2224. 166A30 compares them
            // in addition to the mutable hunter name. Never use the slot as an identity.
            let guild = unsafe { read::<u32>(forge::mem::text_addr(), 0x1857668) };
            owner.id = if guild != 0 && super::character_loaded() {
                unsafe { read(guild, 2256) }
            } else {
                0
            };
            owner.slot = Some(slot);
            owner.staged = None;
        } else if owner.slot != Some(slot) || owner.id == 0 {
            return None;
        }
        owner.phase = event;
        Some((owner.listener.character, owner.id))
    });
    if let Some((handler, id)) = callback {
        handler(event, slot.into(), id);
        if event == api::LOAD {
            projection::commit();
        }
        OWNER.with(|o| {
            if let Some(o) = o {
                o.phase = 0;
            }
        });
    }
}

unsafe extern "C" fn register(
    listener: *const Listener,
    prefix: *const c_char,
    ext: *const c_char,
) -> bool {
    if listener.is_null()
        || prefix.is_null()
        || ext.is_null()
        || unsafe { (*listener).size } < size_of::<Listener>() as u32
    {
        return false;
    }
    let name = unsafe { CStr::from_ptr(prefix) }.to_bytes();
    let ext = unsafe { CStr::from_ptr(ext) }.to_bytes();
    let valid = |v: &[u8]| {
        !v.is_empty()
            && v.len() <= 48
            && v.iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
    };
    if !valid(name)
        || name == b"mhgu-sdk"
        || ext.len() > 24
        || !ext.split(|b| *b == b'.').all(valid)
    {
        return false;
    }
    let accepted = OWNER.with(|owner| {
        if owner.is_some() {
            return false;
        }
        *owner = Some(Owner {
            listener: unsafe { *listener },
            prefix: String::from_utf8(name.to_vec()).unwrap(),
            extension: String::from_utf8(ext.to_vec()).unwrap(),
            slot: None,
            id: 0,
            phase: 0,
            staged: None,
        });
        true
    });
    if accepted {
        let base = forge::mem::text_addr();
        projection::install(base);
        if unsafe { (*listener).size } >= size_of::<api::OnlineListener>() as u32 {
            profile::public::install(base, unsafe {
                (*listener.cast::<api::OnlineListener>()).profile
            });
        }
    }
    accepted
}

fn path(slot: u32, part: u32) -> fs::Result<CString> {
    OWNER.with(|owner| {
        let o = owner
            .as_ref()
            .filter(|o| o.slot == Some(slot) && o.id != 0)
            .ok_or("inactive slot")?;
        let tail = match part {
            api::MAIN => "",
            api::TEMP => ".tmp",
            api::BACKUP => ".bak",
            _ => return Err("invalid file role".into()),
        };
        CString::new(format!(
            "{}:/{}-{slot}.{}{tail}",
            savedata::mount_point(),
            o.prefix,
            o.extension
        ))
        .map_err(|_| "invalid filename".into())
    })
}

fn deliver(data: fs::Result<Option<Vec<u8>>>, ctx: *mut (), sink: Sink) -> u32 {
    match data {
        Ok(Some(bytes)) => {
            unsafe { sink(ctx, bytes.as_ptr(), bytes.len() as u32) };
            1
        }
        Ok(None) => 0,
        Err(_) => 2,
    }
}
unsafe extern "C" fn read_file(slot: u32, role: u32, limit: u32, ctx: *mut (), sink: Sink) -> u32 {
    let data = (|| {
        let _mount = Mount::open()?;
        fs::read(&path(slot, role)?, limit as usize)
    })();
    deliver(data, ctx, sink)
}
unsafe extern "C" fn resource(
    relative: *const c_char,
    limit: u32,
    ctx: *mut (),
    sink: Sink,
) -> u32 {
    if relative.is_null() {
        return 2;
    }
    let Ok(rel) = unsafe { CStr::from_ptr(relative) }.to_str() else {
        return 2;
    };
    if rel.contains([':', '\\']) || rel.split('/').any(|s| matches!(s, "" | "." | "..")) {
        return 2;
    }
    let path = CString::new(format!("{}:/nativeNX/{rel}", fs::romfs_mount())).unwrap();
    deliver(fs::read(&path, limit as usize), ctx, sink)
}

fn commit() -> fs::Result<()> {
    fs::commit(&CString::new(savedata::mount_point()).unwrap())
}

unsafe extern "C" fn stage(slot: u32, ptr: *const u8, len: u32) -> bool {
    if ptr.is_null()
        || len == 0
        || len > i32::MAX as u32
        || !OWNER.with(|o| {
            o.as_ref()
                .is_some_and(|o| o.phase == api::SNAPSHOT && o.slot == Some(slot))
        })
    {
        return false;
    }
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len as usize) };
    let retry = OWNER.with(|o| o.as_ref().and_then(|o| o.staged));
    let result = (|| {
        let _mount = Mount::open()?;
        let temp = path(slot, api::TEMP)?;
        // A successful GU write may have been followed by a failed rename. Do
        // not truncate the only recoverable copy when retrying that same batch.
        if retry == Some(len) && fs::read(&temp, bytes.len())?.as_deref() == Some(bytes) {
            return Ok(());
        }
        fs::write_in_place(&temp, bytes)?;
        // The owner reads TEMP back and validates its own format before finish.
        commit()
    })();
    OWNER.with(|o| {
        if let Some(o) = o {
            o.staged = result.is_ok().then_some(len);
        }
    });
    result.is_ok()
}

extern "C" fn finish(slot: u32, success: bool) -> bool {
    let phase = if success {
        api::COMMITTED
    } else {
        api::ABORTED
    };
    if !OWNER.with(|o| {
        o.as_ref()
            .is_some_and(|o| o.slot == Some(slot) && o.staged.is_some() && o.phase == phase)
    }) {
        return false;
    }
    let result = (|| {
        let _mount = Mount::open()?;
        let temp = path(slot, api::TEMP)?;
        if !success {
            fs::remove(&temp)?;
            return commit();
        }
        let main = path(slot, api::MAIN)?;
        let backup = path(slot, api::BACKUP)?;
        // No equipment file is rotated until both GU and the SDK have succeeded.
        if fs::exists(&main)? {
            fs::remove(&backup)?;
            fs::rename(&main, &backup)?;
        }
        fs::rename(&temp, &main)?;
        commit()
    })();
    if result.is_ok() {
        OWNER.with(|o| {
            if let Some(o) = o {
                o.staged = None;
            }
        });
    }
    result.is_ok()
}

pub(crate) fn publish() {
    static SERVICE: api::Service = api::Service {
        register,
        read_file,
        read_resource: resource,
        stage,
        finish,
        cost: trade::external_cost,
        progress: trade::progress,
        project: projection::project,
        projected: projection::projected,
        registered: projection::registered,
        parameter: projection::parameter,
        art_limit: projection::art_limit,
        art: projection::art,
    };
    unsafe {
        api::publish(&SERVICE);
    }
    projection::publish_menus();
}

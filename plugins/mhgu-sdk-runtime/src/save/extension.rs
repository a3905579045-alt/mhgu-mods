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
    equipment::modifiers::defense::ReactionFn,
    equipment_session::{self as api, Listener, Sink},
    sync::Shared,
};

struct Owner {
    listener: Listener,
    preview: Option<api::TitlePreview>,
    title_outfit: Option<api::TitleOutfit>,
    ready: Option<api::LoadReady>,
    reactions: Option<ReactionFn>,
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

pub(super) fn load_ready() -> bool {
    let check = OWNER.with(|owner| owner.as_ref().and_then(|o| o.ready));
    check.is_none_or(|ready| ready())
}

// 67B544 leaves state 15 only after 67EFC8 has finished releasing the
// opening movie. Start optional work here without delaying that transition.
#[forge::hook(offset = 0x67efc8)]
unsafe fn opening_movie(title: u32) -> u32 {
    let done = original!(title);
    if done != 0 {
        load_ready();
    }
    done
}

pub(crate) fn listener() -> Option<Listener> {
    OWNER.with(|o| o.as_ref().filter(|o| o.id != 0).map(|o| o.listener))
}

pub(crate) fn reactions() -> Option<ReactionFn> {
    OWNER.with(|o| o.as_ref().filter(|o| o.id != 0)?.reactions)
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
    let ready = unsafe { api::OnlineListener::ready(listener) };
    let accepted = OWNER.with(|owner| {
        if owner.is_some() {
            return false;
        }
        *owner = Some(Owner {
            listener: unsafe { *listener },
            preview: unsafe { api::OnlineListener::preview(listener) },
            title_outfit: unsafe { api::OnlineListener::title_outfit(listener) },
            ready,
            reactions: unsafe { api::OnlineListener::reactions(listener) },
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
        if ready.is_some() {
            forge::install_hook!(base, opening_movie);
        }
        projection::install(base);
        if let Some(profile) = unsafe { api::OnlineListener::profile(listener) } {
            let support = unsafe { api::OnlineListener::battle_support(listener) };
            let peer_models = unsafe { api::OnlineListener::peer_models(listener) };
            profile::public::install(base, profile, support, peer_models);
        }
    }
    accepted
}

impl Owner {
    fn path(&self, slot: u32, part: u32) -> fs::Result<CString> {
        let tail = match part {
            api::MAIN => "",
            api::TEMP => ".tmp",
            api::BACKUP => ".bak",
            _ => return Err("invalid file role".into()),
        };
        CString::new(format!(
            "{}:/{}-{slot}.{}{tail}",
            savedata::mount_point(),
            self.prefix,
            self.extension
        ))
        .map_err(|_| "invalid filename".into())
    }
}

fn path(slot: u32, part: u32) -> fs::Result<CString> {
    OWNER.with(|owner| {
        owner
            .as_ref()
            .filter(|o| o.slot == Some(slot) && o.id != 0)
            .ok_or("inactive slot")?
            .path(slot, part)
    })
}

unsafe extern "C" fn read_range(ctx: *const (), offset: u32, out: *mut u8, len: u32) -> bool {
    if ctx.is_null() || out.is_null() || len > isize::MAX as u32 {
        return false;
    }
    let reader = unsafe { &*ctx.cast::<fs::Reader<'_>>() };
    let bytes = unsafe { core::slice::from_raw_parts_mut(out, len as usize) };
    reader.read(offset as usize, bytes).is_ok()
}

/// Only after a successful 3E1208. Never adopt the selected hunter or expose
/// their slot to the ordinary read/stage/finish calls.
pub(crate) unsafe fn title(manager: u32, slot: u32, dest: u32) -> Option<api::Outfit> {
    let (preview, title) = OWNER.with(|owner| {
        let o = owner.as_ref().filter(|o| o.phase == 0)?;
        (o.preview.is_some() || o.title_outfit.is_some()).then_some((o.preview, o.title_outfit))
    })?;
    if manager == 0 || slot >= 3 || !mhgu_sdk::service::on_game_thread() {
        return None;
    }
    // 3E798C: GU 1.4 v198 system payload, excluding the on-disk wrapper.
    // 3E75F8 / 1641B0: the card starts at slot+0xC71BD. 163E0C restores
    // its unaligned +2224 identity at sGuildCard+2256 on actual load.
    let id = unsafe {
        let buffer = read::<u32>(manager, 40);
        let start = 0x18cc78 + slot * 0x11f8c4;
        if buffer == 0
            || read::<u32>(buffer, 0) != 198
            || read::<u32>(buffer, 8) != 28
            || read::<u32>(buffer, 16 + 4 * slot) != start
            || read::<u8>(dest, 1236) == 15
            || read::<u8>(dest, 1240) > 1
        {
            return None;
        }
        read::<u64>(buffer, start + 0xc71bd + 2224)
    };
    if id == 0 {
        return None;
    }
    let _mount = Mount::open().ok()?;
    let (main, temp) = OWNER.with(|owner| {
        let owner = owner.as_ref()?;
        Some((
            owner.path(slot, api::MAIN).ok()?,
            owner.path(slot, api::TEMP).ok()?,
        ))
    })?;
    if fs::exists(&temp).ok()? {
        return None;
    }
    let file = fs::Reader::open(&main).ok()??;
    let mut out = api::Outfit::default();
    let ctx = core::ptr::from_ref(&file).cast();
    let accepted = unsafe {
        if let Some(title) = title {
            title(slot, id, file.len as u32, ctx, read_range, &mut out)
        } else {
            preview?(slot, id, file.len as u32, ctx, read_range, &mut out.view)
        }
    };
    accepted.then_some(out)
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
        fs::commit()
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
            return fs::commit();
        }
        let main = path(slot, api::MAIN)?;
        let backup = path(slot, api::BACKUP)?;
        // No equipment file is rotated until both GU and the SDK have succeeded.
        if fs::exists(&main)? {
            fs::replace(&main, &backup)?;
        }
        fs::rename(&temp, &main)?;
        fs::commit()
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

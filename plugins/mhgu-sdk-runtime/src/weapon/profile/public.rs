//! Optional equipment provider data. Keep the native profile and its opaque
//! attachment together through GU's existing message, room and quest slots.
use super::{Incoming, PLAYERS, ROOM, selection_changed};
use crate::{
    gu::{gu, read, set},
    weapon::projection::{self, Projected},
};
use alloc::sync::Arc;
use mhgu_sdk::{
    equipment::modifiers::Support,
    equipment_session::{
        BattleSupport, BattleSupportFn, Models, PeerEquipment, PeerModels, Profile,
    },
    hunter::party::{Member, Role},
    sync::Shared,
};

type Details = Option<Arc<[u8]>>;
type Published = (Projected, Details);
static PROVIDER: Shared<Option<Profile>> = Shared::new(None);
static PEER_MODELS: Shared<Option<PeerModels>> = Shared::new(None);
static BATTLE_SUPPORT: Shared<Option<BattleSupportFn>> = Shared::new(None);
static PUBLISHED: Shared<Option<Published>> = Shared::new(None);

// GU 1.4 BBABF4 creates a stream over a 2048-byte stack allocation.
// Append only within the actual remaining space, never substitute a shorter
// native record or carry the previous attachment if this one does not fit.
const CAPACITY: usize = 2048;
const HEADER: usize = 6;

pub(crate) fn enabled() -> bool {
    PROVIDER.with(|p| p.is_some())
}

pub(crate) fn reset() {
    PUBLISHED.with(|p| *p = None);
    projection::close_roster(None);
}

unsafe extern "C" fn collect(ctx: *mut (), bytes: *const u8, len: u32) {
    if !bytes.is_null() && (1..=CAPACITY - HEADER).contains(&(len as usize)) {
        let body = unsafe { core::slice::from_raw_parts(bytes, len as usize) };
        unsafe { *ctx.cast::<Details>() = Some(body.into()) };
    }
}

pub(crate) fn commit(view: Option<Projected>, online: bool) {
    let Some(provider) = PROVIDER.with(|p| *p) else {
        return;
    };
    let next = view.map(|v| {
        let mut bytes: Details = None;
        unsafe { (provider.snapshot)((&mut bytes as *mut Details).cast(), collect) };
        (v, bytes)
    });
    let changed = PUBLISHED.with(|current| {
        if *current == next {
            return false;
        }
        *current = next;
        true
    });
    if changed && online {
        selection_changed();
    }
}

pub(super) fn outgoing(source: u32) -> Option<Published> {
    let current = PUBLISHED.with(|p| p.clone())?;
    projection::local_source(source).then_some(current)
}

static SENDING: Shared<Details> = Shared::new(None);

pub(super) fn sending(data: Details, send: impl FnOnce() -> u32) -> u32 {
    let previous = SENDING.with(|p| core::mem::replace(p, data));
    let result = send();
    SENDING.with(|p| *p = previous);
    result
}

// netPlData vtable +24. Only append inside a projected broadcast or reply.
#[forge::hook(offset = 0x1e4d14)]
unsafe fn encode(packet: u32, stream: u32) -> u32 {
    let result = original!(packet, stream);
    let Some(data) = SENDING.with(|p| p.clone()) else {
        return result;
    };
    let Some(provider) = PROVIDER.with(|p| *p) else {
        return result;
    };
    unsafe {
        if read::<u32>(stream, 0) != forge::mem::text_addr() + 0x1787d88
            || read::<u32>(stream, 16) != 2
        {
            return result;
        }
        let buf: u32 = read(stream, 4);
        let used: u32 = read(stream, 8);
        let cap: u32 = read(stream, 12);
        let size = (HEADER + data.len()) as u32;
        if buf == 0 || cap as usize > CAPACITY || cap.saturating_sub(used) < size {
            return result;
        }
        let at = buf + used;
        set(at, 0, provider.tag);
        set(at, 4, data.len() as u16);
        core::ptr::copy_nonoverlapping(data.as_ptr(), (at + HEADER as u32) as *mut u8, data.len());
        set(stream, 8, used + size);
    }
    result
}

// Never retain a native pointer outside its BB98EC dispatch. Some GU
// messages have no matching procedure and never reach the room writer.
#[derive(Default)]
struct Dispatch {
    sender: u32,
    buffer: u32,
    len: u32,
    packet: u32,
    details: Details,
}
static DISPATCH: Shared<Option<Dispatch>> = Shared::new(None);

#[forge::hook(offset = 0xbb98ec)]
unsafe fn dispatch(router: u32, sender: u32, buffer: u32, len: u32) -> u32 {
    let previous = DISPATCH.with(|p| {
        p.replace(Dispatch {
            sender,
            buffer,
            len,
            ..Dispatch::default()
        })
    });
    let result = original!(router, sender, buffer, len);
    DISPATCH.with(|p| *p = previous);
    result
}

// GU has consumed the route, type and all native fields. The cursor gives
// the actual end, so the provider never has to know GU's serialized size.
#[forge::hook(offset = 0x1e4f84)]
unsafe fn decode(packet: u32, stream: u32) -> u32 {
    let result = original!(packet, stream);
    let Some(provider) = PROVIDER.with(|p| *p) else {
        return result;
    };
    DISPATCH.with(|p| unsafe {
        let Some(d) = p else { return };
        if d.buffer == 0
            || d.len as usize > CAPACITY
            || read::<u32>(stream, 0) != forge::mem::text_addr() + 0x1787d88
            || read::<u32>(stream, 4) != d.buffer
            || read::<u32>(stream, 12) != d.len
        {
            return;
        }
        let used: u32 = read(stream, 8);
        let remain = d.len.saturating_sub(used) as usize;
        if remain <= HEADER
            || read::<[u8; 4]>(d.buffer, used) != provider.tag
            || usize::from(read::<u16>(d.buffer, used + 4)) != remain - HEADER
        {
            return;
        }
        d.packet = packet;
        d.details = Some(
            core::slice::from_raw_parts(
                (d.buffer + used + HEADER as u32) as *const u8,
                remain - HEADER,
            )
            .into(),
        );
    });
    result
}

// Freeze GU's fields alongside the attachment at the same 274400 write.
// 202894 has already populated the two bounded name buffers by this point.
pub(super) type Received = (PeerEquipment, Arc<[u8]>);

pub(super) fn peer_models(packet: u32, sender: u32) -> Option<Models> {
    let resolve = PEER_MODELS.with(|f| *f)?;
    let bytes = DISPATCH.with(|p| {
        p.as_ref()
            .filter(|d| d.packet == packet && d.sender == sender)?
            .details
            .clone()
    })?;
    Some(unsafe { resolve(bytes.as_ptr(), bytes.len() as u32) })
}

pub(super) fn incoming(update: &Incoming) -> Option<Received> {
    let bytes = DISPATCH.with(|p| {
        p.as_mut()
            .filter(|d| d.packet == update.packet && d.sender == update.sender)?
            .details
            .take()
    })?;
    let eq = update.packet + 8;
    let native = unsafe { read::<u8>(eq, 1241) };
    let extra = update.identity.and_then(|id| id.style);
    let dedicated = update.identity.is_some_and(|id| id.independent);
    // 62FB78 -> E79C8 and E7A6C read the three art IDs and SP mask.
    let arts: [u16; 3] = unsafe { read(eq, 576) };
    let slots = match update.identity.and_then(super::WeaponIdentity::entry) {
        Some(entry) => projection::extra_limit(entry).slots,
        None if !dedicated && extra.is_none() => projection::art_limit(native).slots,
        // A missing style plugin cannot tell us about trailing empty slots.
        None => arts
            .iter()
            .rposition(|&id| id != 0)
            .map_or(0, |i| (i + 1) as u8),
    };
    let peer = PeerEquipment {
        slot: update.sender,
        name: unsafe { read(eq, 1300) },
        kind: if dedicated {
            0
        } else {
            unsafe { read::<u16>(eq, 28) & 31 }
        },
        style: extra.map_or(u16::from(native), |id| id as u16),
        arts,
        slots,
        sp: unsafe { read(eq, 582) },
    };
    Some((peer, bytes))
}

pub(super) fn resolve_support((peer, bytes): &Received) -> Option<BattleSupport> {
    let effects = if let Some(resolve) = BATTLE_SUPPORT.with(|p| *p) {
        unsafe { resolve(bytes.as_ptr(), bytes.len() as u32, peer.slot) }
    } else {
        let resolve = PROVIDER.with(|p| p.as_ref()?.support)?;
        BattleSupport {
            base: unsafe { resolve(bytes.as_ptr(), bytes.len() as u32, peer.slot) },
            ..Default::default()
        }
    };
    if effects == BattleSupport::default() {
        return None;
    }
    projection::modifiers::enable_support(peer.slot as usize, &effects);
    Some(effects)
}

/// Only a remote actor bound to the matching, frozen GU quest record can
/// originate a shared effect. A lobby profile alone grants no gameplay state.
pub(in crate::weapon) fn support(actor: u32) -> Option<Support> {
    supported_member(actor).map(|(_, support, _)| support.base)
}

pub(in crate::weapon) fn supported_member(actor: u32) -> Option<(Member, BattleSupport, u16)> {
    use crate::weapon::{inventory, party, quest_equipment};
    if !mhgu_sdk::service::on_game_thread() {
        return None;
    }
    let member = party::find(actor)?;
    if member.role != Role::Remote || projection::fixed_outfit() {
        return None;
    }
    let manager = unsafe { read::<u32>(forge::mem::text_addr(), super::MANAGER) };
    let eq = unsafe { inventory::actor_equipment(actor) };
    if eq == 0
        || unsafe { read::<u32>(eq, 1292) } != actor
        || quest_equipment::source(eq) != manager + 1500 + 1376 * u32::from(member.slot)
    {
        return None;
    }
    ROOM.with(|room| {
        let frozen = room[member.index()].departure.as_ref()?;
        let support = frozen.support?;
        if frozen.manager != manager {
            return None;
        }
        // A peer can be using a different style of the very same weapon.
        // Do not consult the receiving player's saved style preferences.
        let style = frozen.details.as_ref()?.0.style;
        Some((member, support, style))
    })
}

pub(in crate::weapon) fn inspect(slot: u32, quest: bool, keys: u32) -> bool {
    if slot as usize >= PLAYERS || crate::weapon::party::simulated_slot(slot as usize) {
        return false;
    }
    let manager = unsafe { read::<u32>(forge::mem::text_addr(), super::MANAGER) };
    if manager == 0 || unsafe { gu!(0x27617c, manager, slot) } == 0 {
        return false;
    }
    let data = ROOM.with(|room| {
        let member = &room[slot as usize];
        let profile = if quest {
            member.departure.as_ref()?
        } else {
            &member.profile
        };
        profile
            .details
            .as_ref()
            .filter(|_| profile.manager == manager)
            .cloned()
    });
    let (Some((peer, bytes)), Some(provider)) = (data, PROVIDER.with(|p| *p)) else {
        return false;
    };
    unsafe { (provider.inspect)(&peer, keys, bytes.as_ptr(), bytes.len() as u32) }
}

pub(in crate::weapon) fn close() {
    if let Some(provider) = PROVIDER.with(|p| *p) {
        unsafe { (provider.inspect)(core::ptr::null(), 0, core::ptr::null(), 0) };
    }
}

pub(crate) fn install(
    base: u32,
    provider: Profile,
    support: Option<BattleSupportFn>,
    models: Option<PeerModels>,
) {
    PEER_MODELS.with(|p| *p = models);
    PROVIDER.with(|p| *p = Some(provider));
    BATTLE_SUPPORT.with(|p| *p = support);
    forge::install_hook!(base, encode);
    forge::install_hook!(base, dispatch);
    forge::install_hook!(base, decode);
}

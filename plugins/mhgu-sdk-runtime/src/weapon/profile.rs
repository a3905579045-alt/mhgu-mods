//! Weapon identity and optional public details follow GU room and departure records.
mod room;
mod native;
pub(crate) mod public;
pub(super) use room::{bind_room, forget_hunter};
use super::{
    gu, inventory, local_hunter, model, projection::models,
    records::{self, DisplayEquipment},
    style::{Entry, active_equipment, controller, registered_entry},
};
use mhgu_sdk::{
    equipment_session::{BattleSupport, Models},
    sync::Shared,
};

const MANAGER: u32 = 0x1885b58;
const NETWORK: u32 = 0x18843f0;
const ATTR: u32 = 1400;
const STOCK_FLAGS: u32 = 0xf;
// netPlData serializes all 32 bits of mAttr. GU checks bit 0 to request a reply.
const TAG: u32 = 0x4d70_0000;
const TAG_MASK: u32 = 0xfff0_0000;
const EQUIPMENT_TAG: u32 = 0x9800_0000;
const EQUIPMENT_MASK: u32 = 0xfe00_0000;
const CUSTOM_PARAMS_MAGIC: u32 = u32::from_le_bytes(*b"WCM2");
const PLAYERS: usize = 4;

fn custom_params_checksum(id: u16, upgrade: u16, params: [u8; 8]) -> u32 {
    let mut hash = crate::equipment::wide::mix(CUSTOM_PARAMS_MAGIC, u32::from(id));
    hash = crate::equipment::wide::mix(hash, u32::from(upgrade));
    for byte in params {
        hash = crate::equipment::wide::mix(hash, u32::from(byte));
    }
    hash
}

#[derive(Clone, Copy)]
struct WeaponIdentity {
    independent: bool,
    style: Option<u32>,
    weapon: u32,
    display: Option<DisplayEquipment>,
}

impl WeaponIdentity {
    fn entry(self) -> Option<&'static Entry> {
        if let Some(w) = self.display
            && w.definition.native.is_none()
        {
            return w.definition.entry;
        }
        registered_entry(self.style?)
            .filter(|entry| entry.kind.is_none() && entry.style.weapon == self.weapon)
    }

    unsafe fn decode(packet: u32, sender: usize, body: u16) -> Result<Option<Self>, ()> {
        let flags: u32 = unsafe { read(packet + ATTR) };
        let independent = flags & EQUIPMENT_MASK == EQUIPMENT_TAG;
        let style = (flags & TAG_MASK == TAG).then_some((flags >> 4) & 0xffff);
        // Even a peer without any registered high IDs must strip the
        // transport bytes before GU copies the armor into the room.
        let mut display = unsafe { native::decode(packet, sender)? };
        if independent {
            let id = (flags >> 1) as u16;
            let upgrade = u16::from((flags >> 17) as u8);
            let mut custom_params = None;
            if unsafe { read::<u32>(packet + 48) } == CUSTOM_PARAMS_MAGIC {
                let raw = unsafe { read::<[u8; 8]>(packet + 52) };
                let checksum = unsafe { read::<u32>(packet + 60) };
                // Strip the SDK payload from the weapon's native union before GU reads it.
                unsafe { super::set(packet, 48, [0u32; 6]) };
                if raw != [0; 8] && checksum == custom_params_checksum(id, upgrade, raw) {
                    custom_params = Some(crate::equipment::inventory::WeaponParameters::Custom(raw));
                }
            }
            display = DisplayEquipment::registered(id, upgrade)
                .filter(|w| w.definition.native.is_none())
                .or_else(|| models::peer_display(body, id, upgrade));
            if let Some(w) = &mut display {
                w.parameters = custom_params;
                let jewels = unsafe { read(packet + 42) };
                if super::decorations::fits(*w, jewels) {
                    w.jewels = jewels;
                }
            }
        }
        // Keep an unresolved tag distinct from an untagged GU loadout.
        Ok(
            (independent || style.is_some() || display.is_some()).then(|| Self {
                independent,
                style,
                weapon: unsafe { equipment_weapon(packet + 8) },
                display,
            }),
        )
    }
}

// GU can carry provider details on an ordinary untagged weapon. Keep both
// parts together even when GU freezes an empty record for the quest.
#[derive(Clone, Default)]
struct EquipmentProfile {
    manager: u32,
    identity: Option<WeaponIdentity>,
    details: Option<public::Received>,
    support: Option<BattleSupport>,
}

impl EquipmentProfile {
    fn identity(&self, manager: u32) -> Option<WeaponIdentity> {
        self.identity.filter(|_| self.manager == manager)
    }

    // A disconnect can remove the party member before GU destroys its actor.
    // Retire the observer outside the room lock, even without an actor pointer.
    fn stop_observing(&self, slot: usize) {
        if self.support.is_some() {
            let last = ROOM.with(|room| {
                room.iter().all(|member| {
                    member.departure.as_ref().is_none_or(|p| p.support.is_none())
                })
            });
            super::projection::modifiers::stop_support(slot, last);
        }
        reset_observer(slot, self.support);
    }
}

fn reset_observer(slot: usize, support: Option<BattleSupport>) {
    if let Some(observe) = support.and_then(|s| s.base.observe) {
        observe(&mhgu_sdk::equipment::modifiers::condition::Sample {
            slot: slot as u8,
            reset: true,
            ..Default::default()
        });
    }
}

#[derive(Default)]
struct RoomSlot {
    profile: EquipmentProfile,
    departure: Option<EquipmentProfile>,
    actor: u32,
    pending: Option<[f32; 3]>,
}

impl RoomSlot {
    fn bind(&mut self, actor: u32) {
        if self.actor != actor {
            self.actor = actor;
            self.pending = None;
        }
    }
}

static ROOM: Shared<[RoomSlot; PLAYERS]> = Shared::new([const { RoomSlot {
    profile: EquipmentProfile { manager: 0, identity: None, details: None, support: None },
    departure: None,
    actor: 0,
    pending: None,
} }; PLAYERS]);

struct Incoming {
    sender: u32,
    packet: u32,
    manager: u32,
    identity: Option<WeaponIdentity>,
    models: Models,
}
static RECEIVING: Shared<Option<Incoming>> = Shared::new(None);

unsafe fn read<T: Copy>(address: u32) -> T {
    unsafe { (address as *const T).read_unaligned() }
}

pub(crate) unsafe fn equipment_weapon(equipment: u32) -> u32 {
    if equipment != 0 && unsafe { inventory::is_native_local(equipment) }
        && let Some(kind) = inventory::selected_native()
    {
        return u32::from(kind);
    }
    u32::from(unsafe { read::<u8>(equipment + 1236) })
}

pub(crate) fn selection_changed() {
    unsafe {
        let base = forge::mem::text_addr();
        let network: u32 = read(base + NETWORK);
        if network != 0 {
            let dirty: unsafe extern "C" fn(u32) = core::mem::transmute(base + 0x22e474);
            dirty(network);
        }
    }
}

pub(super) unsafe fn status_entry(equipment: u32) -> Option<&'static Entry> {
    if let Some(w) = unsafe { records::display(equipment) } {
        return w.definition.entry.or_else(|| unsafe { native_status_entry(equipment) });
    }
    unsafe { native_status_entry(equipment) }
}

pub(super) unsafe fn native_status_entry(equipment: u32) -> Option<&'static Entry> {
    unsafe {
        if equipment != 0
            && (inventory::is_native_local(equipment)
                || inventory::is_local_room(equipment)
                || equipment == inventory::actor_equipment(local_hunter()))
        {
            return active_equipment(equipment);
        }
        crate::weapon::party::record_style(equipment)
            .or_else(|| room(equipment).and_then(WeaponIdentity::entry))
    }
}

unsafe fn room(equipment: u32) -> Option<WeaponIdentity> {
    unsafe {
        let manager: u32 = read(forge::mem::text_addr() + MANAGER);
        if manager == 0 || !(manager + 7004..manager + 12508).contains(&equipment) {
            return None;
        }
        let slot = (equipment - manager - 7004) / 1376;
        let peer = ROOM.with(|room| room[slot as usize].profile.identity(manager))?;
        if equipment != manager + 7004 + 1376 * slot
            || gu!(0x27617c, manager, slot) != equipment
            || peer.weapon != equipment_weapon(equipment)
        {
            return None;
        }
        Some(peer)
    }
}

pub(super) unsafe fn room_display(equipment: u32) -> Option<DisplayEquipment> {
    unsafe { room(equipment) }?.display
}

// 27745C transfers a room record to a specific quest slot via 26E600.
// Keep even an untagged departure independent of later room updates.
pub(super) unsafe fn copy_departure(dest: u32, source: u32) {
    let manager: u32 = unsafe { read(forge::mem::text_addr() + MANAGER) };
    if manager == 0 || dest < manager + 1500 || dest >= manager + 7004 || source == dest {
        return;
    }
    let offset = dest - manager - 1500;
    if offset % 1376 != 0 {
        return;
    }
    let from_room = source == manager + 7004 + offset;
    let index = (offset / 1376) as usize;
    let (mut frozen, previous) = ROOM.with(|room| {
        let profile = &room[index].profile;
        let next = if from_room && profile.manager == manager {
            profile.clone()
        } else {
            EquipmentProfile::default()
        };
        (next, room[index].departure.take())
    });
    if let Some(old) = previous {
        old.stop_observing(index);
    }
    // Decode once per departure, outside the room lock. Later lobby changes
    // do not affect a running quest or grant a replacement slot its old effects.
    frozen.support = frozen.details.as_ref().and_then(public::resolve_support);
    let display = frozen.identity.and_then(|p| p.display);
    ROOM.with(|room| room[index].departure = Some(frozen));
    if from_room {
        records::remember(dest, display);
    }
}

// A tagged but unresolved style must suppress the fallback for untagged packets.
unsafe fn peer_in_slot(slot: usize, equipment: u32) -> Option<WeaponIdentity> {
    let equipment = super::quest_equipment::source(equipment);
    if equipment == 0 {
        return None;
    }
    let manager: u32 = unsafe { read(forge::mem::text_addr() + MANAGER) };
    let peer = ROOM.with(|room| {
        let member = room.get(slot)?;
        if equipment == manager + 1500 + 1376 * slot as u32
            && let Some(snapshot) = &member.departure
        {
            snapshot.identity(manager)
        } else {
            member.profile.identity(manager)
        }
    })?;
    if unsafe { equipment_weapon(equipment) } != peer.weapon {
        return None;
    }
    Some(peer)
}

pub(super) unsafe fn peer_style(slot: usize, equipment: u32) -> Option<Option<&'static Entry>> {
    unsafe { peer_in_slot(slot, equipment).map(WeaponIdentity::entry) }
}

pub(super) unsafe fn peer_display_in_slot(slot: usize, equipment: u32) -> Option<DisplayEquipment> {
    unsafe { peer_in_slot(slot, equipment) }?.display
}

pub(super) unsafe fn quest_display(manager: u32, slot: u32, equipment: u32) -> Option<DisplayEquipment> {
    // GU copies the room equipment to its quest array before creating a peer.
    if equipment != manager + 1500 + 1376 * slot {
        return None;
    }
    let mut weapon = unsafe { peer_display_in_slot(slot as usize, equipment) }?;
    if weapon.definition.native.is_none() {
        let jewels = unsafe { read(equipment + 34) };
        weapon.jewels = if super::decorations::fits(weapon, jewels) {
            jewels
        } else {
            [0; 3]
        };
    }
    Some(weapon)
}

pub(super) unsafe fn peer_model(actor: u32, equipment: u32) -> Option<DisplayEquipment> {
    unsafe {
        let manager: u32 = read(forge::mem::text_addr() + MANAGER);
        if manager == 0 || actor == 0 || crate::weapon::party::controlled(actor).is_some() {
            return None;
        }
        // The four native room/quest actors occupy manager +28 through +40.
        let slot = (0..PLAYERS).find(|&i| read::<u32>(manager + 28 + 4 * i as u32) == actor)?;
        peer_display_in_slot(slot, equipment)
    }
}

unsafe fn advertised(equipment: u32, shown: Option<DisplayEquipment>, flags: u32) -> u32 {
    if equipment == 0 || flags & !STOCK_FLAGS != 0 {
        return flags;
    }
    if let Some(item) = shown {
        if let Some(n) = item.definition.native {
            let style = super::style::active(u32::from(n.kind));
            return style.map_or(flags, |e| TAG | (e.style.id << 4) | flags);
        }
        // Current GU senders pass only the reply bit. Leave any other flags intact.
        if flags & !1 == 0 {
            return EQUIPMENT_TAG
                | (u32::from(item.upgrade) << 17)
                | (u32::from(item.definition.equipment.id.get()) << 1)
                | flags;
        }
        return flags;
    }
    let id = unsafe { active_equipment(equipment) }.map_or(0, |entry| entry.style.id);
    if id == 0 {
        flags
    } else {
        TAG | (id << 4) | flags
    }
}

// Resolve exactly once, including jewels. Send GU's own aggregate copy
// with a legal carrier, leaving the selected hunter and physical slot alone.
unsafe fn send_equipment(equipment: u32, flags: u32, send: impl FnOnce(u32, u32) -> u32) -> u32 {
    if crate::weapon::party::simulated_equipment(equipment) {
        return 0;
    }
    if equipment == 0 || unsafe { read::<u8>(equipment + 1236) } == 15 {
        return send(equipment, flags);
    }
    if let Some((view, bytes)) = public::outgoing(equipment)
        && let Some(copy) = (unsafe { super::quest_equipment::Equipment::projected(equipment, &view) })
    {
        return public::sending(bytes, || unsafe { send_native(copy.address(), flags, send) });
    }
    unsafe { send_native(equipment, flags, send) }
}

unsafe fn send_native(equipment: u32, flags: u32, send: impl FnOnce(u32, u32) -> u32) -> u32 {
    let shown = unsafe { records::display(equipment) };
    let flags = unsafe { advertised(equipment, shown, flags) };
    let wide = shown.filter(|w| w.definition.native.is_some());
    let custom =
        shown.filter(|w| w.definition.native.is_none() && flags & EQUIPMENT_MASK == EQUIPMENT_TAG);
    let stamp = wide.is_some() || native::active();
    let custom_bytes = custom.map_or([0; 8], DisplayEquipment::custom_bytes);
    let custom_jewels = custom.map(|w| {
        if super::decorations::fits(w, w.jewels) {
            w.jewels
        } else {
            [0; 3]
        }
    });
    if !stamp
        && custom_bytes == [0; 8]
        && custom_jewels.is_none_or(|jewels| jewels == unsafe { read::<[u16; 3]>(equipment + 34) })
    {
        return send(equipment, flags);
    }
    let mut copy = unsafe { read::<[u32; 344]>(equipment) };
    let at = copy.as_mut_ptr() as u32;
    if stamp {
        unsafe { native::prepare(at, wide, flags) };
    }
    if let Some(w) = custom {
        unsafe { super::set(at, 34, custom_jewels.unwrap_or([0; 3])) };
        if custom_bytes != [0; 8] {
            let checksum = custom_params_checksum(
                w.definition.equipment.id.get(),
                w.upgrade,
                custom_bytes,
            );
            unsafe {
                super::set(at, 40, CUSTOM_PARAMS_MAGIC);
                super::set(at, 44, custom_bytes);
                super::set(at, 52, checksum);
                super::set(at, 56, [0u32; 2]);
            }
        }
    }
    if let Some(w) = shown {
        records::with_record(at + 24, w, || send(at, flags))
    } else {
        send(at, flags)
    }
}

#[forge::hook(offset = 0x202640)]
unsafe fn broadcast(process: u32, equipment: u32, flags: u32) -> u32 {
    unsafe { send_equipment(equipment, flags, |eq, attr| original!(process, eq, attr)) }
}

#[forge::hook(offset = 0x202764)]
unsafe fn unicast(process: u32, equipment: u32, flags: u32, target: u32) -> u32 {
    unsafe {
        send_equipment(equipment, flags, |eq, attr| {
            original!(process, eq, attr, target)
        })
    }
}

#[forge::hook(offset = 0x202894)]
unsafe fn receive(process: u32, packet: u32, sender: u32) {
    if sender as usize >= PLAYERS {
        return original!(process, packet, sender);
    }
    if crate::weapon::party::simulated_slot(sender as usize) {
        return;
    }
    unsafe {
        let manager: u32 = read(forge::mem::text_addr() + MANAGER);
        let handles = public::peer_models(packet, sender).unwrap_or_default();
        let Ok(identity) = WeaponIdentity::decode(packet, sender as usize, handles.weapon) else {
            return;
        };
        crate::weapon::party::discard(sender as usize);
        let prior = ROOM
            .with(|room| room[sender as usize].profile.identity(manager))
            .and_then(|p| p.display);
        let room_eq = manager + 7004 + 1376 * sender;
        let previous_models = models::visible(room_eq);
        let previous = RECEIVING.with(|pending| {
            pending.replace(Incoming {
                sender,
                packet,
                manager,
                identity,
                models: handles,
            })
        });
        original!(process, packet, sender);
        RECEIVING.with(|pending| *pending = previous);
        let shown = DisplayEquipment::key;
        let current = models::visible(room_eq);
        let weapon_changed = prior.map(shown) != identity.and_then(|p| p.display).map(shown);
        if manager != 0 && (weapon_changed || previous_models != current) {
            let actor: u32 = read(manager + 28 + sender * 4);
            let equipment = inventory::actor_equipment(actor);
            if equipment != 0
                && actor != local_hunter()
                && equipment == manager + 7004 + 1376 * sender
                && read::<u32>(equipment + 1292) == actor
                && (7..=21).contains(&(read::<u16>(equipment + 28) & 31))
            {
                if weapon_changed || current[0] != previous_models[0] {
                    model::refresh_weapon(actor, equipment + 24);
                }
                for i in 1..6 {
                    if current[i] != previous_models[i] {
                        gu!(0x2861c4, actor, equipment + 24 + 44 * i as u32);
                    }
                }
            }
        }
    }
}

// Both the hunter and Prowler packets pass through the native record writer.
#[forge::hook(offset = 0x274400)]
unsafe fn replace_equipment(manager: u32, slot: u32, equipment: u32) -> u32 {
    if slot >= 4 {
        return original!(manager, slot, equipment);
    }
    crate::weapon::party::discard(slot as usize);
    // The Prowler writer has no matching hunter packet and clears both fields.
    let accepted = RECEIVING.with(|pending| {
        pending.take_if(|p| p.sender == slot && p.packet + 8 == equipment && p.manager == manager)
    });
    let handles = accepted.as_ref().map(|p| p.models).unwrap_or_default();
    let next = accepted.map_or_else(EquipmentProfile::default, |packet| EquipmentProfile {
        manager,
        identity: packet.identity,
        details: public::incoming(&packet),
        support: None,
    });
    let previous = ROOM.with(|room| core::mem::take(&mut room[slot as usize].profile));
    let room = manager + 7004 + 1376 * slot;
    let extended = next.identity.and_then(|p| p.display).is_some()
        || previous.identity(manager).and_then(|p| p.display).is_some();
    let out = original!(manager, slot, equipment);
    records::remember(room, None);
    let visible = unsafe {
        models::peer_visible(room, handles, next.identity.and_then(|i| i.display))
    };
    models::bind(room, visible);
    ROOM.with(|room| room[slot as usize].profile = next);
    // 274400 copies the decoded cEquip, including its empty +1292.
    // Restore the owner before 202894 recalculates stats and 26E964 needs
    // this link to schedule the hunter's initial armor requests.
    if extended && unsafe { equipment_weapon(room) } != 15 {
        let actor = ROOM.with(|room| room[slot as usize].actor);
        unsafe {
            if actor != 0 && read::<u32>(manager + 28 + 4 * slot) == actor
                && inventory::actor_equipment(actor) == room && read::<u8>(actor + 5068) & 8 == 0
            {
                gu!(0x26fd90, room, actor);
            }
        }
    }
    out
}

fn clear_slot(manager: u32, slot: usize) {
    if slot >= PLAYERS {
        return;
    }
    models::bind(manager + 7004 + slot as u32 * 1376, Default::default());
    models::bind(manager + 1500 + slot as u32 * 1376, Default::default());
    super::projection::close_roster(Some(slot as u32));
    let old = ROOM.with(|room| core::mem::take(&mut room[slot]));
    if let Some(frozen) = old.departure {
        frozen.stop_observing(slot);
        if frozen.identity(manager).and_then(|p| p.display).is_some() {
            records::remember(manager + 1500 + slot as u32 * 1376, None);
        }
    }
}

#[forge::hook(offset = 0x2776d4)]
unsafe fn remove_player(manager: u32, slot: u32) -> u32 {
    native::leave(slot as usize);
    unsafe { controller::remove_player(manager, slot as usize) };
    crate::weapon::party::clear(Some(slot as usize));
    clear_slot(manager, slot as usize);
    original!(manager, slot)
}

#[forge::hook(offset = 0x273be0)]
unsafe fn reset_manager(manager: u32) -> u32 {
    native::reset();
    unsafe { controller::reset() };
    crate::weapon::party::clear(None);
    for slot in 0..PLAYERS {
        clear_slot(manager, slot);
    }
    original!(manager)
}

pub(super) fn install(base: u32) {
    room::install(base);
    forge::install_hook!(base, broadcast);
    forge::install_hook!(base, unicast);
    forge::install_hook!(base, receive);
    forge::install_hook!(base, replace_equipment);
    forge::install_hook!(base, remove_player);
    forge::install_hook!(base, reset_manager);
}

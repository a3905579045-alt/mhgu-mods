//! Optional GU box page and private cEquip overrides. No changes to the save's seven slots.
use super::{gu, inventory, profile::public, quest_equipment, read, set, style};
use crate::equipment::{inventory::WeaponParameters, private_weapon};
use crate::save::extension;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::{
    equipment::modifiers::Modifiers,
    equipment_session::{self as api, Loadout},
    sync::Shared,
    weapon::customization::{CustomParams, PROJECTION_KEYS},
};

mod battle;
pub(crate) use battle::{before_affinity, guarded, in_battle, melee, tick};
pub(super) use battle::{enter, leave};
mod box_menu;
mod element;
pub(crate) mod models;
pub(crate) mod modifiers;
mod preview;
pub(super) use preview::title;
mod scene_menu;
pub(super) mod smithy_menu;
mod status_menu;
pub(super) use status_menu::close_roster;
mod vitals;
pub(crate) use box_menu::input;
pub(crate) use scene_menu::{native_back, publish_menus};

// Keep the registry entry beside the exact private cEquip. The old and new
// equipment can coexist during refresh. GU only ever sees a native style byte.
#[derive(Clone, Copy)]
pub(crate) struct Projected {
    pub view: Loadout,
    models: api::Models,
    modifiers: Modifiers,
    extra: Option<&'static style::Entry>,
}

impl PartialEq for Projected {
    fn eq(&self, other: &Self) -> bool {
        self.view == other.view
            && self.models == other.models
            && self.modifiers == other.modifiers
            && self.extra.map(|e| e.style.id) == other.extra.map(|e| e.style.id)
    }
}

static ACTIVE: Shared<Option<Projected>> = Shared::new(None);
static CHANGED: AtomicBool = AtomicBool::new(false);

pub(crate) fn reset() {
    CHANGED.store(false, Relaxed);
    public::reset();
    scene_menu::reset();
    smithy_menu::reset();
    battle::reset();
    if ACTIVE.with(|v| v.is_some()) {
        quest_equipment::refresh(None);
    }
    ACTIVE.with(|v| *v = None);
    box_menu::reset();
}

fn global(offset: u32) -> u32 {
    unsafe { read(forge::mem::text_addr(), offset) }
}

fn local_scene() -> Option<(u8, bool)> {
    let scene = global(0x188ca48);
    if scene == 0 {
        return None;
    }
    // 276278 indexes the manager with 3F8398's local room slot.
    let slot = unsafe { read::<u32>(scene, 48) };
    if slot >= 4 {
        return None;
    }
    let quest = match unsafe { read::<u32>(scene, 28) } {
        2..=4 => false,
        5 | 6 | 8 => true, // 3F8634
        _ => return None,
    };
    Some((slot as u8, quest))
}

fn flags() -> u32 {
    let scene = global(0x188ca48);
    if scene == 0
        || !matches!(unsafe { read::<u32>(scene, 28) }, 2..=4)
        || inventory::hunter_equipment().is_none()
    {
        return api::BLOCKED;
    }
    let mut flags = match unsafe { read::<u8>(scene, 76) } {
        0 | 7 => api::HUB,
        1..=6 => 0,
        _ => api::BLOCKED,
    };
    if online() {
        flags |= api::ONLINE;
    }
    if mhgu_sdk::scene::Scene::has_quest_data() {
        flags |= api::QUEST_READY;
    }
    flags
}

fn online() -> bool {
    let network = global(0x18843f0);
    network != 0 && unsafe { gu!(0x227ba8, network) != 0 }
}

pub(crate) fn install(base: u32) {
    private_weapon::install(base);
    box_menu::install(base);
    battle::install(base);
}

pub(crate) extern "C" fn art_limit(style: u8) -> api::ArtLimit {
    if style > 5 {
        return api::ArtLimit::default();
    }
    let base = forge::mem::text_addr();
    // 2778AC and 54AD6C use separate tables for slot count and SP limit.
    unsafe {
        api::ArtLimit {
            slots: read::<u32>(base, 0x1628430 + 4 * u32::from(style)).min(3) as u8,
            sp: read(base, 0x16398ac + u32::from(style)),
        }
    }
}

pub(crate) unsafe extern "C" fn art(
    kind: u16,
    id: u16,
    name: *mut *const core::ffi::c_char,
) -> bool {
    let player = global(0x1897f78);
    let mgr = global(0x1885b58);
    // 548B7C filters the character's unlocked list with the native category.
    if player == 0
        || mgr == 0
        || (kind != 0 && !(7..=21).contains(&kind))
        || kind == 12
        || !(1..=u16::from(crate::save::styles::LAST_ART)).contains(&id)
        || unsafe {
            gu!(0x524040, player, u32::from(id)) == 0
                || gu!(
                    0x277848,
                    mgr,
                    u32::from(kind).wrapping_sub(7),
                    u32::from(id)
                ) == 0
        }
    {
        return false;
    }
    if !name.is_null() {
        unsafe { *name = api::art_text(id, 0) };
    }
    true
}

extern "C" fn art_description(id: u16) -> *const core::ffi::c_char {
    unsafe { api::art_text(id, 2) }
}

// Registered IDs never share the native equipment kind namespace. Passing
// kind zero to art() above selects the shared (non-exclusive) Hunter Arts.
pub(crate) extern "C" fn registered(kind: u16, id: u16, upgrade: u16) -> u32 {
    slots(0, kind, id, upgrade)
}

fn slots(handle: u16, kind: u16, id: u16, upgrade: u16) -> u32 {
    models::display(handle, id, upgrade)
        .filter(|w| {
            w.definition.equipment.weapon.get() == kind
                && !w.definition.kind.ranged
                && w.definition.model.is_some()
        })
        .and_then(|w| w.definition.entry)
        .map_or(u32::MAX, |entry| u32::from(entry.style.art_slots.min(3)))
}

pub(crate) unsafe extern "C" fn parameter(actor: u32, key: u32, out: *mut i32) -> bool {
    // The public API accepts a raw actor ID. Check the current local owner
    // before following the actor pointer, including during slot replacement.
    if actor == 0
        || key == 0
        || out.is_null()
        || !private_weapon::active()
        || unsafe { super::local_hunter() } != actor
    {
        return false;
    }
    let eq = unsafe { inventory::actor_equipment(actor) };
    // During a refresh two cEquip objects can point at the same actor.
    // A preview or another hunter must not inherit a borrowed cEquip's parameters.
    let Some(value) = private_weapon::get(eq, |projected| {
        if unsafe { read::<u32>(eq, 1292) } != actor {
            return None;
        }
        projected
            .view
            .weapon
            .parameters
            .iter()
            .find(|p| p.key == key)
            .map(|p| p.value)
    })
    .flatten() else {
        return false;
    };
    unsafe { out.write(value) };
    true
}

pub(crate) fn negative_affinity(record: u32) -> Option<u8> {
    private_weapon::get(record.checked_sub(24)?, |p| p.view.weapon.negative_affinity)
}

pub(super) fn model(eq: u32) -> Option<super::records::DisplayEquipment> {
    let (id, handle) =
        private_weapon::get(eq, |v| (v.view.weapon.registered_look, v.models.visible[0]))?;
    if id == 0 {
        return None;
    }
    models::display(handle, id, 0)
}

// 13C208 reads the row count before checking the requested row. During
// scene setup the table can still be absent.
pub(super) fn table_ready(tables: u32, kind: u16) -> bool {
    let offset = match kind {
        1..=5 => 60,
        6 => 248,
        7..=11 => 80 + 4 * u32::from(kind - 7),
        13..=21 => 100 + 4 * u32::from(kind - 13),
        _ => return false,
    };
    tables != 0 && unsafe { read::<u32>(tables, offset) != 0 }
}

fn extra_styles(kind: u16) -> impl Iterator<Item = &'static style::Entry> {
    style::entries(u32::from(kind).wrapping_sub(7))
        .filter(move |e| kind != 12 && (7..=21).contains(&kind) && e.kind.is_none())
}

pub(super) fn extra_limit(entry: &style::Entry) -> api::ArtLimit {
    let mut limit = art_limit(0);
    if entry.kind.is_some() || entry.style.independent || entry.style.art_slots != 0 {
        limit.slots = entry.style.art_slots;
    }
    limit
}

pub(super) static PROJECTION: api::ProjectionService = api::ProjectionService {
    get: style_record,
    art_description,
    project: project_with,
    weapon_modifiers: modifiers::weapon_modifiers,
    active: modifiers::active,
};

unsafe extern "C" fn style_record(kind: u16, index: u32, out: *mut api::StyleRecord) -> bool {
    let entry = if kind == 0 {
        u16::try_from(index)
            .ok()
            .and_then(inventory::weapon_type)
            .map(|(entry, _)| entry)
    } else {
        extra_styles(kind).nth(index as usize)
    };
    let Some(entry) = entry else {
        return false;
    };
    let Some(out) = core::ptr::NonNull::new(out) else {
        return false;
    };
    unsafe {
        out.write(api::StyleRecord {
            id: entry.style.id as u16,
            limit: extra_limit(entry),
            name: entry.name.as_ptr(),
            details: entry.details.as_ptr(),
        });
    }
    true
}

// A registered weapon can opt individual, byte-sized parameters into its
// existing customization payload. Other tags stay private to the projection.
fn custom_params(weapon: &api::WeaponData) -> Option<CustomParams> {
    let mut bytes = CustomParams::default();
    for p in weapon.parameters.iter().filter(|p| p.key != 0) {
        if let Some(i) = PROJECTION_KEYS
            .iter()
            .position(|key| *key == p.key.to_le_bytes())
        {
            bytes[i] = u8::try_from(p.value).ok()?;
        }
    }
    Some(bytes)
}

fn valid(projected: &Projected) -> bool {
    let loadout = &projected.view;
    let tables = global(0x1856b18);
    if tables == 0
        || !models::valid(loadout, projected.models)
        || loadout.style > 5
        || loadout.skills.iter().any(|&id| id >= 352)
        || loadout.elements.iter().any(|&id| !(0..=9).contains(&id))
    {
        return false;
    }
    for (i, part) in loadout.parts.iter().enumerate() {
        if i == 0 {
            if !(7..=21).contains(&part.kind)
                || part.kind == 12
                || !(1..=255).contains(&part.row)
                || loadout.appearances[0] > 255
            {
                return false;
            }
        } else if usize::from(part.kind) != i {
            return false;
        }
        if part.row != 0 {
            if !table_ready(tables, part.kind) {
                return false;
            }
            for row in [part.row, loadout.appearances[i]] {
                if row != 0
                    && unsafe { gu!(0x13c208, tables, u32::from(part.kind), u32::from(row)) == 0 }
                {
                    return false;
                }
            }
        }
    }
    let w = &loadout.weapon;
    let kind = loadout.parts[0].kind;
    let mut limit = projected
        .extra
        .map_or_else(|| art_limit(loadout.style), extra_limit);
    let mut art_kind = kind;
    if w.registered_kind == 0 && (w.registered_id != 0 || w.registered_look != 0) {
        return false;
    }
    if w.registered_kind != 0 {
        let count = slots(
            projected.models.weapon,
            w.registered_kind,
            w.registered_id,
            w.upgrade,
        );
        if count > 3
            || custom_params(w).is_none()
            || kind != 7
            || loadout.style != 0
            || loadout.appearances[0] != 0
            || (w.registered_look != 0
                && slots(
                    projected.models.visible[0],
                    w.registered_kind,
                    w.registered_look,
                    0,
                ) > 3)
        {
            return false;
        }
        limit.slots = count as u8;
        art_kind = 0;
    }
    if !private_weapon::valid(tables, kind, w) {
        return false;
    }
    if loadout.sp & !7 != 0 || loadout.sp.count_ones() > u32::from(limit.sp) {
        return false;
    }
    for (i, &id) in loadout.arts.iter().enumerate() {
        if id == 0 && loadout.sp & (1 << i) == 0 {
            continue;
        }
        if i >= usize::from(limit.slots)
            || loadout.arts[..i].contains(&id)
            || !unsafe { art(art_kind, id, core::ptr::null_mut()) }
        {
            return false;
        }
    }
    true
}

pub(crate) unsafe extern "C" fn project(data: *const Loadout) -> bool {
    apply(unsafe { data.as_ref() }.map(|&view| Projected {
        view,
        models: api::Models::default(),
        extra: None,
        modifiers: Modifiers::default(),
    }))
}

unsafe extern "C" fn project_with(
    data: *const Loadout,
    id: u16,
    modifiers: *const Modifiers,
) -> bool {
    let Some(&view) = (unsafe { data.as_ref() }) else {
        return false;
    };
    let outfit = api::Outfit {
        view,
        ..Default::default()
    };
    unsafe { project_outfit(&outfit, id, modifiers) }
}

unsafe extern "C" fn project_outfit(
    data: *const api::Outfit,
    id: u16,
    modifiers: *const Modifiers,
) -> bool {
    let (Some(&api::Outfit { view, models }), Some(&modifiers)) =
        (unsafe { data.as_ref() }, unsafe { modifiers.as_ref() })
    else {
        return false;
    };
    let extra = if id == 0 {
        None
    } else {
        if view.style != 0 || view.weapon.registered_kind != 0 {
            return false;
        }
        let Some(entry) = extra_styles(view.parts[0].kind).find(|e| e.style.id == u32::from(id))
        else {
            return false;
        };
        Some(entry)
    };
    apply(Some(Projected {
        view,
        models,
        extra,
        modifiers,
    }))
}

fn apply(next: Option<Projected>) -> bool {
    if extension::listener().is_none() {
        return false;
    }
    if next.as_ref().is_some_and(|view| !valid(view)) {
        return false;
    }
    // Even equal GU views may have different provider details.
    CHANGED.store(true, Relaxed);
    if ACTIVE.with(|a| *a == next) {
        return true;
    }
    if !quest_equipment::refresh(next.as_ref()) {
        return false;
    }
    if next.is_some_and(|v| v.view.events & api::MELEE != 0) {
        crate::monster::damage::enable();
    }
    if next.is_some_and(|v| v.view.events & api::ELEMENT_DAMAGE != 0) {
        element::enable();
    }
    ACTIVE.with(|a| *a = next);
    true
}

/// A provider may bind, debit and roll back during one callback. Publish once
/// after it returns, when both the private view and the provider agree.
pub(crate) fn commit() {
    if CHANGED.swap(false, Relaxed) && public::enabled() {
        public::commit(ACTIVE.with(|v| *v), online());
    }
}

// A local rebuild can lose its model table between maps. Keep the provider's
// saved preference, but stop advertising a view the hunter could not bind.
pub(super) fn unavailable() {
    ACTIVE.with(|v| *v = None);
    public::commit(None, online());
}

pub(super) fn fixed_outfit() -> bool {
    matches!(
        mhgu_sdk::scene::Scene::quest_rank(),
        Some(mhgu_sdk::monster::QuestRank::Arena)
    )
}

fn permitted() -> bool {
    (public::enabled() || !online()) && inventory::hunter_equipment().is_some() && !fixed_outfit()
}

pub(crate) extern "C" fn projected() -> bool {
    ACTIVE.with(|v| v.is_some()) && permitted()
}

pub(super) fn local_source(source: u32) -> bool {
    permitted()
        && (inventory::hunter_equipment() == Some(source)
            || unsafe { inventory::is_local_room(source) })
}

pub(super) fn selected(slot: u32, source: u32) -> Option<Projected> {
    let selected = ACTIVE.with(|v| *v)?;
    let scene = global(0x188ca48);
    (slot < 4 && scene != 0 && unsafe { gu!(0x3f8398, scene) } == slot && local_source(source))
        .then_some(selected)
}

// Keep native inventory queries independent of the hunter manager during startup.
pub(crate) fn local_binding() -> Option<u32> {
    if !private_weapon::active() {
        return None;
    }
    let eq = unsafe { inventory::local_equipment() };
    bound(eq).then_some(eq)
}

pub(crate) fn bound(eq: u32) -> bool {
    private_weapon::get(eq, |_| ()).is_some()
}
/// Some(None) is a private loadout with no extra GU style. Never look up
/// the Classic preference for these equipment records.
pub(super) fn bound_style(eq: u32) -> Option<Option<&'static style::Entry>> {
    private_weapon::get(eq, |p| p.extra)
}

pub(super) fn forget(eq: u32) {
    models::bind(eq, Default::default());
    private_weapon::remove(eq);
}

pub(super) unsafe fn fill(dest: u32, projected: &Projected) -> bool {
    let view = &projected.view;
    let w = &view.weapon;
    let display = if w.registered_kind == 0 {
        None
    } else {
        let (Some(mut weapon), Some(params)) = (
            models::display(projected.models.weapon, w.registered_id, w.upgrade),
            custom_params(w),
        ) else {
            return false;
        };
        if params != CustomParams::default() {
            weapon.parameters = Some(WeaponParameters::Custom(params));
        }
        Some(weapon)
    };
    if !private_weapon::bind(dest, projected) {
        return false;
    }
    // Install only after the source and the private row have both been
    // accepted, before GU recalculates this new copy for the first time.
    modifiers::enable(&projected.modifiers);
    // GU checks native Partbreaker in 176AD0. Direct part damage skips
    // that resolver, including on outfits with only native skills.
    if view.skills.contains(&177) {
        modifiers::impact::enable_break(forge::mem::text_addr());
    }
    super::records::remember(dest, display);
    models::bind(dest, models::bindings(projected.models));
    unsafe {
        for (i, part) in view.parts.iter().enumerate() {
            let record = dest + 24 + i as u32 * 44;
            // Retain GU's vtable and the destination-owned skill scratch pointer at +40.
            set(record, 4, [0u32; 9]);
            set(record, 4, part.kind);
            set(record, 6, part.row);
            if i == 0 {
                set(record, 4, part.kind | (u16::from(w.level.level - 1) << 5));
                // Only the private record holds the modification flags or kinsect.
                match part.kind {
                    11 | 13 => set(record, 16, u32::from(w.modifications)),
                    20 => set(record, 16, w.insect),
                    _ => {}
                }
            } else if i < 6 {
                // GU DB09C selects +8 for armour visuals and keeps +6 for combat.
                set(record, 8, view.appearances[i]);
            }
            gu!(0xe1018, dest + 4, i as u32, 0xffff);
        }
        set(dest, 1236, (view.parts[0].kind - 7) as u8);
        set(dest, 1241, view.style);
        set(dest, 576, view.arts);
        set(dest, 582, u16::from(view.sp));
    }
    true
}

/// DEE34 has collected the seven native records. Replace base equipment values before
/// E1FE4 applies GU's independent food, item and quest modifiers.
pub(super) unsafe fn after_base(stats: u32) {
    let Some(view) = private_weapon::get(stats - 4, |p| p.view) else {
        return;
    };
    unsafe {
        set(stats, 332, view.attack);
        set(stats, 334, view.affinity);
        set(stats, 338, view.elements);
        set(stats, 342, view.amounts);
        set(stats, 346, view.defense);
        set(stats, 348, view.resistances);
        // The native calculation already consumed the private weapon level
        // (sharpness, coatings, shell rows, melodies, phials and kinsect).
        let skills = read::<u32>(stats, 392);
        if skills != 0 {
            core::ptr::write_bytes((skills + 4) as *mut u8, 0, 964);
            set(skills, 928, view.skills);
            set(skills, 968, [0xffu8; 20]);
            let mut bits = [0u32; 11];
            // A base recalculation can happen in the middle of a temporary
            // effect. Rebuild its bits without adding it to the permanent list.
            let active = modifiers::temporary_skills(stats - 4);
            for id in view
                .skills
                .into_iter()
                .chain(active)
                .filter(|&id| id != 0 && id < 352)
            {
                bits[usize::from(id / 32)] |= 1u32 << (id % 32);
            }
            set(skills, 988, bits);
        }
    }
}

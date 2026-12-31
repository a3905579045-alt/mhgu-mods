//! Private meshes belong to a provider's visible cEquip records. Neither the
//! native model tables nor the shared equipment catalogue acquire new rows.
use super::inventory;
use crate::{
    gu::{gu, read},
    weapon::{
        records::DisplayEquipment,
        resource::{self, Load},
    },
};
use alloc::{boxed::Box, collections::BTreeMap, vec::Vec};
use core::{
    ffi::{CStr, c_char},
    sync::atomic::{AtomicBool, Ordering},
};
use mhgu_sdk::{
    armor::ArmorPart,
    equipment::{ModelInfo, ModelKey, ModelPath},
    equipment_session::{Loadout, ModelDescriptor, Models},
    sync::Shared,
    weapon::{
        EquipmentId, EquipmentLevel, EquipmentModel, EquippedWeapon, WeaponEquipment,
        style::part_motion::Offhand,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Paths<'a> {
    kind: u16,
    id: u16,
    archive: &'a CStr,
    model: &'a CStr,
    offhand: Option<&'a CStr>,
    chain: Option<&'a CStr>,
    female: Option<&'a CStr>,
    female_chain: Option<&'a CStr>,
}

#[derive(Clone, Copy)]
struct Asset {
    paths: Paths<'static>,
    dedicated: Option<inventory::RegisteredEquipment>,
}

static ASSETS: Shared<Vec<Asset>> = Shared::new(Vec::new());
static ENABLED: AtomicBool = AtomicBool::new(false);

fn keep(path: &CStr) -> &'static CStr {
    Box::leak(Box::<CStr>::from(path))
}

pub(super) unsafe extern "C" fn register(desc: *const ModelDescriptor) -> u16 {
    if !mhgu_sdk::service::on_game_thread() {
        return 0;
    }
    let Some(d) = (unsafe { desc.as_ref() }) else {
        return 0;
    };
    let path = |ptr: *const c_char| (!ptr.is_null()).then(|| unsafe { CStr::from_ptr(ptr) });
    let (Some(archive), Some(model)) = (path(d.archive), path(d.model)) else {
        return 0;
    };
    let p = Paths {
        kind: d.kind,
        id: d.id,
        archive,
        model,
        offhand: path(d.offhand_model),
        chain: path(d.chain),
        female: path(d.female_model),
        female_chain: path(d.female_chain),
    };
    let armor = d.id == 0 && (1..=5).contains(&d.kind);
    if [
        Some(archive),
        Some(model),
        p.offhand,
        p.chain,
        p.female,
        p.female_chain,
    ]
    .into_iter()
    .flatten()
    .any(|s| !(1..64).contains(&s.to_bytes().len()) || !s.to_bytes().is_ascii())
        || (d.id == 0 && !matches!(d.kind, 1..=5 | 7..=11 | 13..=21))
        || (p.offhand.is_some() && d.id == 0 && !matches!(d.kind, 8 | 10 | 14 | 16 | 17 | 18 | 21))
        || (!armor && (p.chain.is_some() || p.female.is_some() || p.female_chain.is_some()))
        || (p.female_chain.is_some() && p.female.is_none())
    {
        return 0;
    }
    if let Some(i) = ASSETS.with(|a| a.iter().position(|v| v.paths == p)) {
        return i as u16 + 1;
    }
    if ASSETS.with(|a| {
        a.len() >= usize::from(u16::MAX - 1)
            || (p.id != 0
                && a.iter()
                    .any(|v| v.paths.id == p.id && v.paths.kind != p.kind))
    }) {
        return 0;
    }
    let paths = || Paths {
        kind: d.kind,
        id: d.id,
        archive: keep(archive),
        model: keep(model),
        offhand: p.offhand.map(keep),
        chain: p.chain.map(keep),
        female: p.female.map(keep),
        female_chain: p.female_chain.map(keep),
    };
    let (paths, dedicated) = if d.id != 0 {
        let Some(id) = EquipmentId::new(d.id) else {
            return 0;
        };
        let Some((entry, kind)) = inventory::weapon_type(d.kind).filter(|(_, k)| !k.ranged) else {
            return 0;
        };
        if inventory::definition(d.id)
            .is_some_and(|row| row.equipment.weapon != EquippedWeapon::Custom(kind.id))
        {
            return 0;
        }
        let template = inventory::offhand_template(d.kind);
        if p.offhand.is_some() && template.is_none() {
            return 0;
        }
        let paths = paths();
        let offhand = paths.offhand.zip(template).map(|(model, t)| {
            &*Box::leak(Box::new(Offhand {
                model,
                motions: t.motions,
                overlay: t.overlay,
            }))
        });
        // Only a display identity. The private GU row owns the actual stats.
        // Copied preview records can still query any public u8 variant.
        static LEVELS: [EquipmentLevel; 256] = [EquipmentLevel {
            attack: 0,
            element_values: [0; 2],
            defense: 0,
            affinity: 0,
            slots: 0,
            sharpness_type: 0,
            sharpness_level: 0,
        }; 256];
        (
            paths,
            Some(inventory::RegisteredEquipment {
                entry: Some(entry),
                equipment: Box::leak(Box::new(WeaponEquipment {
                    id,
                    weapon: EquippedWeapon::Custom(kind.id),
                    rarity: 1,
                    elements: Default::default(),
                    special_skill: 0,
                    sound_material: 0,
                    sound_request: 0,
                    price: 0,
                    price_change_level: 0,
                    limit_level: 0,
                })),
                custom: None,
                native: None,
                kind: inventory::Presentation {
                    ranged: false,
                    icon: kind.icon,
                },
                levels: &LEVELS,
                sharpness: &[],
                name: entry.weapon_name.unwrap_or(c""),
                details: c"",
                model: Some(EquipmentModel {
                    archive: paths.archive,
                    model: paths.model,
                }),
                offhand,
            }),
        )
    } else {
        (paths(), None)
    };
    let handle = ASSETS.with(|a| {
        a.push(Asset { paths, dedicated });
        a.len() as u16
    });
    ENABLED.store(true, Ordering::Release);
    handle
}

fn get(handle: u16) -> Option<Asset> {
    let i = handle.checked_sub(1)?;
    ASSETS.with(|assets| assets.get(usize::from(i)).copied())
}

pub(crate) fn count() -> u16 {
    ASSETS.with(|a| a.len() as u16)
}

pub(crate) fn info(handle: u16) -> Option<ModelInfo> {
    let p = get(handle)?.paths;
    let mut info = ModelInfo::new(ModelKey::Private(handle), p.kind, p.id, None);
    info.archive = ModelPath::copy_from(Some(p.archive));
    info.model = ModelPath::copy_from(Some(p.model));
    info.offhand_model = ModelPath::copy_from(p.offhand);
    info.chain = ModelPath::copy_from(p.chain);
    info.female_model = ModelPath::copy_from(p.female);
    info.female_chain = ModelPath::copy_from(p.female_chain);
    Some(info)
}

pub(in crate::weapon) fn is_archive(path: &CStr) -> bool {
    enabled() && ASSETS.with(|a| a.iter().any(|v| v.paths.archive == path))
}

pub(super) fn display(handle: u16, id: u16, upgrade: u16) -> Option<DisplayEquipment> {
    if handle == 0 {
        return DisplayEquipment::registered(id, upgrade);
    }
    let definition = get(handle)?.dedicated?;
    if definition.equipment.id.get() != id || upgrade > 255 {
        return None;
    }
    Some(DisplayEquipment {
        definition,
        upgrade,
        jewels: [0; 3],
        parameters: None,
    })
}

pub(super) fn valid(view: &Loadout, models: Models) -> bool {
    let w = &view.weapon;
    if w.registered_kind == 0 && models.weapon != 0 {
        return false;
    }
    for (i, handle) in models.visible.into_iter().enumerate() {
        if handle == 0 {
            continue;
        }
        let Some(asset) = get(handle) else {
            return false;
        };
        let part = view.parts[i];
        if i == 0 && w.registered_kind != 0 {
            let id = if w.registered_look == 0 {
                w.registered_id
            } else {
                w.registered_look
            };
            if asset.paths.id != id || asset.paths.kind != w.registered_kind {
                return false;
            }
        } else if part.row == 0 || asset.paths.id != 0 || asset.paths.kind != part.kind {
            return false;
        }
    }
    w.registered_kind == 0 || w.registered_look != 0 || models.visible[0] == models.weapon
}

// A record can be copied with the outfit (E175C) or replaced individually
// (DADF0). Carry the same policy through previews and frozen peer snapshots.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PartBinding {
    pub handle: u16,
    pub isolate_traits: bool,
    pub weapon_appearance: u16,
}

static VISIBLE: Shared<BTreeMap<u32, PartBinding>> = Shared::new(BTreeMap::new());

pub(super) fn bindings(models: Models) -> [PartBinding; 6] {
    core::array::from_fn(|i| PartBinding {
        handle: models.visible[i],
        isolate_traits: models.isolate_traits,
        weapon_appearance: if i == 0 { models.weapon_appearance } else { 0 },
    })
}

pub(in crate::weapon) fn bind(eq: u32, visible: [PartBinding; 6]) {
    if !enabled() {
        if visible == [PartBinding::default(); 6] {
            return;
        }
        ENABLED.store(true, Ordering::Release);
    }
    VISIBLE.with(|map| {
        for (i, binding) in visible.into_iter().enumerate() {
            let record = eq + 24 + 44 * i as u32;
            if binding == PartBinding::default() {
                map.remove(&record);
            } else {
                map.insert(record, binding);
            }
        }
    });
}

pub(in crate::weapon) fn visible(eq: u32) -> [PartBinding; 6] {
    if !enabled() {
        return Default::default();
    }
    VISIBLE.with(|map| {
        core::array::from_fn(|i| {
            map.get(&(eq + 24 + 44 * i as u32))
                .copied()
                .unwrap_or_default()
        })
    })
}

pub(crate) fn part(record: u32) -> PartBinding {
    if !enabled() {
        return PartBinding::default();
    }
    VISIBLE.with(|map| map.get(&record).copied().unwrap_or_default())
}

pub(in crate::weapon) fn replace_part(dest: u32, src: Option<u32>) {
    if !enabled() {
        return;
    }
    VISIBLE.with(|map| {
        if let Some(binding) = src.and_then(|src| map.get(&src)).copied() {
            map.insert(dest, binding);
        } else {
            map.remove(&dest);
        }
    });
}

fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

// A remote attachment can only select a resource already bound on this host.
// Verify the public weapon ID and the native categories before applying a mesh.
pub(in crate::weapon) fn peer_display(
    handle: u16,
    id: u16,
    upgrade: u16,
) -> Option<DisplayEquipment> {
    (handle != 0)
        .then(|| display(handle, id, upgrade))
        .flatten()
}

pub(in crate::weapon) unsafe fn peer_visible(
    eq: u32,
    handles: Models,
    weapon: Option<DisplayEquipment>,
) -> [PartBinding; 6] {
    let mut visible = bindings(handles);
    for (i, binding) in visible.iter_mut().enumerate() {
        let Some(asset) = get(binding.handle) else {
            binding.handle = 0;
            continue;
        };
        let record = eq + 24 + i as u32 * 44;
        let matched = if i == 0 && weapon.is_some() {
            weapon.is_some_and(|w| {
                w.definition.native.is_none()
                    && asset.dedicated.is_some()
                    && w.definition.equipment.weapon.get() == asset.paths.kind
            })
        } else {
            asset.dedicated.is_none()
                && unsafe {
                    read::<u16>(record, 4) & 31 == asset.paths.kind && read::<u16>(record, 6) != 0
                }
        };
        if !matched {
            binding.handle = 0;
        }
    }
    visible
}

pub(in crate::weapon) fn skin(eq: u32) -> Option<DisplayEquipment> {
    if !enabled() {
        return None;
    }
    let handle = part(eq + 24).handle;
    let id = get(handle)?.paths.id;
    display(handle, id, 0)
}

pub(in crate::weapon) fn dedicated(handle: u16) -> bool {
    get(handle).is_some_and(|a| a.dedicated.is_some())
}

/// GU 288D10 has already selected the carrier's PWL and motion banks.
/// Replace only the pending mesh (and armor chain) before 289670 consumes it.
pub(in crate::weapon) unsafe fn prepare(
    actor: u32,
    slot: u32,
    part: u32,
    native: impl FnOnce() -> u32,
) -> u32 {
    if !enabled()
        || actor == 0
        || part == 0
        || unsafe { read::<u8>(actor, 5068) } & 8 != 0
        || unsafe { read::<u32>(part, 4988) } == u32::MAX
    {
        return native();
    }
    let index = match slot {
        0..=4 => {
            1 + ArmorPart::from_model_slot(slot as u8)
                .unwrap()
                .table_index()
        }
        7 | 8 => 0,
        _ => return native(),
    };
    let eq = unsafe { read::<u32>(actor, 5060) };
    let record = eq + 24 + 44 * index as u32;
    let Some(asset) = get(self::part(record).handle).filter(|v| {
        v.dedicated.is_none() && eq != 0 && unsafe { read::<u16>(record, 4) } & 31 == v.paths.kind
    }) else {
        return native();
    };
    let paths = asset.paths;
    let (mesh, chain) = if slot == 8 {
        let Some(offhand) = paths.offhand else {
            return native();
        };
        (offhand, None)
    } else if let Some(female) = paths.female
        && unsafe {
            let gender: unsafe extern "C" fn(u32) -> u32 =
                core::mem::transmute(read::<u32>(read::<u32>(actor, 0), 356));
            gender(actor) == 1
        }
    {
        (female, paths.female_chain)
    } else {
        (paths.model, paths.chain)
    };
    enum Wait {
        Pending,
        Missing,
    }
    let request = |kind, path| match resource::request_async(kind, path) {
        Load::Ready(ptr) => Ok(ptr),
        Load::Pending => Err(Wait::Pending),
        Load::Missing => Err(Wait::Missing),
    };
    let load = || {
        request(0x2124df0, paths.archive)?;
        let mesh = request(0x21251c8, mesh)?;
        let chain = chain.map(|path| request(0x2124e80, path)).transpose()?;
        Ok((mesh, chain.unwrap_or_default()))
    };
    match load() {
        Err(Wait::Pending) => 0,
        Err(Wait::Missing) => native(),
        Ok((mesh, chain)) => unsafe {
            let result = native();
            gu!(0x3071f8, part, mesh);
            if slot <= 4 {
                gu!(0x307238, part, chain);
                gu!(0x307278, part, 0);
            }
            result
        },
    }
}

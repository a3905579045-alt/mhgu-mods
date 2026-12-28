//! Additional quest species and custom variants. GU still allocates and initializes the native actor.
use crate::save::CHARACTER;
use alloc::collections::BTreeMap;
use mhgu_sdk::{
    monster::{
        MonsterKind,
        services::{MonsterRegistryV1, MonsterRegistryV2},
        species,
    },
    sync::Shared,
};
mod custom;
mod hunt;
pub(crate) mod icon;
mod notes;
mod registration;
pub(crate) mod response;
mod rows;
mod spawn;
mod templates;

struct Definition {
    layout: u32,
    actor: spawn::SpeciesActor,
    data: custom::Data,
    callbacks: response::Callbacks,
    // GU's per-quest row at +272: largest, smallest, slain, captured.
    encounter: [u16; 4],
    credited: bool,
}
struct Registry {
    defs: BTreeMap<MonsterKind, Definition>,
    rows: rows::Rows,
}

static REGISTRY: Shared<Registry> = Shared::new(Registry {
    defs: BTreeMap::new(),
    rows: rows::Rows::new(),
});

fn retail(id: u32) -> Option<u32> {
    let address = forge::mem::text_addr() + 0x1597ea4;
    let entries = unsafe { &*(address as *const [[u32; 2]; rows::FIRST]) };
    entries
        .iter()
        .find(|entry| entry[0] == id)
        .map(|entry| entry[1])
}

pub(crate) fn install_resource_hook() {
    custom::install_resource_hook();
}

pub(crate) fn common_large(id: MonsterKind) -> bool {
    REGISTRY.with(|registry| {
        registry
            .defs
            .get(&id)
            .is_some_and(|d| d.data.base_template.is_none())
    })
}

pub(crate) fn is_retail(id: MonsterKind) -> bool {
    retail(id.get().into()).is_some()
}

pub(crate) fn registered(id: MonsterKind) -> bool {
    REGISTRY.with(|registry| registry.defs.contains_key(&id))
}

// The second instruction of 50B64 is PC-relative. Read GU's immutable table
// directly instead of running a relocated copy of its prologue.
#[forge::hook(offset = 0x50b64)]
unsafe fn index(raw: u32) -> u32 {
    retail(raw)
        .or_else(|| {
            let id = MonsterKind(u16::try_from(raw).ok()?);
            REGISTRY.with(|registry| registry.defs.get(&id).map(|d| d.layout))
        })
        .unwrap_or(u32::MAX)
}

extern "C" fn is_native_species(id: MonsterKind) -> bool {
    mhgu_sdk::service::on_game_thread() && retail(id.get().into()).is_some()
}

extern "C" fn is_registered_species(id: MonsterKind) -> bool {
    mhgu_sdk::service::on_game_thread() && registered(id)
}

unsafe extern "C" fn query_hunting_record(
    id: MonsterKind,
    out: *mut species::HuntingRecord,
) -> bool {
    if !mhgu_sdk::service::on_game_thread() || out.is_null() {
        return false;
    }
    let Some([largest, smallest, slain, captured]) = player_record(id.get().into()) else {
        return false;
    };
    unsafe {
        out.write(species::HuntingRecord {
            largest,
            smallest,
            slain,
            captured,
        });
    }
    true
}

pub(crate) fn install() {
    static SERVICE: species::Service = species::Service {
        register: registration::register,
        is_native: is_native_species,
        is_registered: is_registered_species,
        hunting_record: query_hunting_record,
    };
    static API: MonsterRegistryV2 = MonsterRegistryV2 {
        base: MonsterRegistryV1 {
            species: &SERVICE,
            notes: &notes::SERVICE,
        },
        register_many: registration::register_many,
    };
    unsafe {
        API.publish();
    }
}

fn player_record(raw: u32) -> Option<[u16; 4]> {
    let kind = MonsterKind(u16::try_from(raw).ok()?);
    registered(kind).then(|| {
        CHARACTER.with(|save| {
            save.species_records
                .get(&kind.get())
                .copied()
                .unwrap_or_default()
        })
    })
}

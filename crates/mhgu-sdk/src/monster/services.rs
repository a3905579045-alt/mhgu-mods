//! Provider ABI. Grouped monster services published once by the resident runtime.
use super::{MonsterKind, ailments, behavior, direction, hit, network, species};
use crate::service::Endpoint;

macro_rules! group {
    ($name:ident, $key:literal, $tag:literal, { $($field:ident: $ty:ty),+ $(,)? } $(, $fallback:expr)?) => {
        #[repr(C)]
        pub struct $name {
            $(pub $field: $ty,)+
        }

        impl $name {
            const ENDPOINT: Endpoint<Self> = Endpoint::new($key, *$tag);

            /// # Safety
            /// Publish once from the resident runtime on the serialized init thread.
            pub unsafe fn publish(&'static self) -> bool {
                unsafe { Self::ENDPOINT.publish(self) }
            }

            fn current() -> Option<&'static Self> {
                unsafe { Self::ENDPOINT.find_on_game_thread() }$(.or_else($fallback))?
            }

            $(pub(super) fn $field() -> Option<$ty> {
                Self::current().map(|api| api.$field)
            })+
        }
    };
}

/// Original registry prefix. Both versions share the same definitions and notes.
#[repr(C)]
pub struct MonsterRegistryV1 {
    pub species: &'static species::Service,
    pub notes: &'static species::notes::Service,
}

/// On the game thread, validate the entire `entries` slice before publishing
/// any species. On a definition error write the zero-based index to `failed`
/// and return the same status as the MGR1 single-species registration.
/// The caller owns the slice, its nested pointers and the output word for
/// the duration of the call. Texture paths and callbacks remain resident.
pub type RegisterMany = unsafe extern "C" fn(
    entries: *const species::SpeciesRegistration,
    count: usize,
    failed: *mut usize,
) -> i32;

#[repr(C)]
pub struct MonsterRegistryV2 {
    pub base: MonsterRegistryV1,
    pub register_many: RegisterMany,
}

const MGR1: Endpoint<MonsterRegistryV1> = Endpoint::new(c"mhgu::MonsterRegistryV1", *b"MGR1");
const MGR2: Endpoint<MonsterRegistryV2> = Endpoint::new(c"mhgu::MonsterRegistryV2", *b"MGR2");

impl MonsterRegistryV1 {
    /// # Safety
    /// Publish once from the resident runtime on the serialized init thread.
    pub unsafe fn publish(&'static self) -> bool {
        unsafe { MGR1.publish(self) }
    }
}

impl MonsterRegistryV2 {
    /// # Safety
    /// Publish once from the resident runtime on the serialized init thread.
    pub unsafe fn publish(&'static self) -> bool {
        unsafe { self.base.publish() && MGR2.publish(self) }
    }

    pub(super) fn current() -> Option<(&'static MonsterRegistryV1, Option<RegisterMany>)> {
        if let Some(api) = unsafe { MGR2.find_on_game_thread() } {
            Some((&api.base, Some(api.register_many)))
        } else {
            unsafe { MGR1.find_on_game_thread() }.map(|api| (api, None))
        }
    }
}

group!(MonsterBehaviorV3, c"mhgu::MonsterBehaviorV3", b"MHB3", {
    behavior: &'static behavior::Service,
    query: &'static behavior::QueryService,
    destroy: &'static behavior::DestroyService,
    register: extern "C" fn(MonsterKind, &'static behavior::BehaviorExt) -> bool,
});

group!(MonsterCombatV2, c"mhgu::MonsterCombatV2", b"MCB2", {
    hit: &'static hit::Service,
    damage: &'static hit::DamageService,
    ailments: &'static ailments::Service,
    directions: &'static direction::Service,
    register: extern "C" fn(MonsterKind, &'static hit::CombatHooks) -> bool,
}, || MonsterCombatV3::current().map(|api| &api.base));

/// MCB2 is the frozen prefix. Only clients opting into lifetime hit tracking need MCB3.
#[repr(C)]
pub struct MonsterCombatV3 {
    pub base: MonsterCombatV2,
    pub once_per_hunter: extern "C" fn(MonsterKind) -> bool,
}

impl MonsterCombatV3 {
    const ENDPOINT: Endpoint<Self> = Endpoint::new(c"mhgu::MonsterCombatV3", *b"MCB3");

    /// # Safety
    /// Publish once from the resident runtime on the serialized init thread.
    pub unsafe fn publish(&'static self) -> bool {
        unsafe { self.base.publish() && Self::ENDPOINT.publish(self) }
    }

    pub(super) fn current() -> Option<&'static Self> {
        unsafe { Self::ENDPOINT.find_on_game_thread() }
    }
}

group!(MonsterNetworkV1, c"mhgu::MonsterNetworkV1", b"MNW1", {
    replication: &'static network::Service,
    checked: &'static network::CheckedService,
});

use crate::{
    TYPE,
    armament::{ARMAMENTS, Armament, CATEGORY_BYTE, MOVESET_BYTE, WeaponCategory},
    infusion,
    media::Media,
    moveset::Graph,
    rivers, ruins, starscourge,
};
use core::{
    ffi::CStr,
    sync::atomic::{AtomicU32, Ordering},
};
use mhgu_sdk::{
    equipment::{
        EquipmentManager, EquipmentSlot, EquipmentTarget, EquipmentTargetKind, EquipmentView,
        InstanceHandle, ParamField, ParamType, ParamView, TemplateId,
        traits::{ArtGaugeSource, TraitArtGaugeContext, TraitTemplate},
    },
    weapon::{
        EquipmentId,
        customization::{self, CustomParams},
        style::{
            RegisterError,
            action::{Actions, MotionBanks},
            part_motion::Socket,
        },
    },
};

pub struct Set {
    pub armament: &'static Armament,
    pub graph: Graph,
    pub motions: MotionBanks<1>,
    pub hands: [Socket; 2],
    pub back: [Socket; 2],
    pub media: Media,
}

static SETS: &[&Set] = &[&starscourge::SET, &ruins::SET, &rivers::SET];

pub static ACTIONS: Actions = {
    let mut actions = Actions::new(0);
    let mut i = 0;
    while i < SETS.len() {
        let moves = SETS[i].graph.moves;
        let mut j = 0;
        while j < moves.len() {
            actions = actions.with(moves[j].slot);
            j += 1;
        }
        i += 1;
    }
    actions
};

static TEMPLATE: TraitTemplate = TraitTemplate {
    on_art_gauge: Some(on_art_gauge),
    ..TraitTemplate::new(
        c"tarnished:moveset",
        &[
            ParamField::required(c"set", ParamType::Str),
            ParamField::optional(c"category", ParamType::Str),
        ],
        instantiate,
    )
};
static TEMPLATE_ID: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn on_art_gauge(_handle: InstanceHandle, raw_ctx: *mut TraitArtGaugeContext) {
    let Some(ctx) = (unsafe { raw_ctx.as_mut() }) else {
        return;
    };
    let eligible = ctx.source == ArtGaugeSource::Hit as u8
        || (ctx.source == ArtGaugeSource::Alchemy as u8 && ctx.alchemy_kind < 6);
    if !eligible || ctx.player == 0 {
        return;
    }
    let Some(params) = (unsafe { customization::params_for_actor(ctx.player) }) else {
        return;
    };
    if infusion::resolve(params).art_gauge_bonus {
        ctx.multiplier *= 1.2;
    }
}

unsafe extern "C" fn instantiate(
    target: EquipmentTarget,
    params: *const ParamView,
) -> InstanceHandle {
    if target.kind != EquipmentTargetKind::ExtendedWeapon {
        return 0;
    }
    let view = unsafe { &*params };
    let Some(name) = view.get_cstr(c"set") else {
        return 0;
    };
    let Some(index) = ARMAMENTS
        .iter()
        .position(|s| s.name.as_bytes() == name.to_bytes())
    else {
        return 0;
    };
    let key = view.get_cstr(c"category").map(CStr::to_bytes);
    let Some(category) = ARMAMENTS[index].category(key) else {
        return 0;
    };
    ((category as usize) << 8) | (index + 1)
}

pub fn register() -> Result<(), RegisterError> {
    let manager = EquipmentManager::current().ok_or(RegisterError::Invalid)?;
    let id = manager
        .traits()
        .register_template(&TEMPLATE)
        .map_err(|_| RegisterError::Invalid)?;
    TEMPLATE_ID.store(id.get(), Ordering::Release);
    Ok(())
}

#[derive(Clone, Copy)]
pub struct Binding {
    pub weapon: u16,
    pub set: &'static Set,
    pub category: WeaponCategory,
    pub params: CustomParams,
}

impl Binding {
    /// Both formats use the same ordered armament table. Only Classic needs
    /// to resolve a trait. Never fall back when a feature index is invalid.
    fn from_params(
        weapon: u16,
        params: CustomParams,
        classic: impl FnOnce(TemplateId) -> Option<InstanceHandle>,
    ) -> Option<Self> {
        let (moveset, category) = if params[MOVESET_BYTE] != 0 {
            (params[MOVESET_BYTE], params[CATEGORY_BYTE])
        } else {
            let handle = classic(TemplateId::new(TEMPLATE_ID.load(Ordering::Acquire))?)?;
            (handle as u8, (handle >> 8) as u8)
        };
        let armament = ARMAMENTS.get(usize::from(moveset.checked_sub(1)?))?;
        let set = *SETS.iter().find(|s| core::ptr::eq(s.armament, *armament))?;
        Some(Self {
            weapon,
            set,
            category: WeaponCategory::from_raw(category)?,
            params,
        })
    }

    pub fn for_panel(weapon: u16, params: CustomParams) -> Option<Self> {
        Self::from_params(weapon, params, |template| {
            let manager = EquipmentManager::current()?;
            let target = manager.weapons().target(EquipmentId::new(weapon)?)?;
            manager.traits().resolve_for_target(target, template)
        })
    }
}

pub unsafe fn resolve(actor: u32) -> Option<Binding> {
    let manager = EquipmentManager::current()?;
    let EquipmentView::Weapon { class, id, .. } =
        (unsafe { manager.equipped(actor, EquipmentSlot::Weapon) })?
    else {
        return None;
    };
    if class != TYPE.get() {
        return None;
    }
    let params = unsafe { customization::params_for_actor(actor) }?;
    Binding::from_params(id, params, |template| unsafe {
        manager.traits().resolve_for_actor(actor, template)
    })
}

/// Mounts follow the displayed mesh even when an entirely different weapon
/// supplies the combat moveset. A fitting-room actor has no combat parameters.
pub unsafe fn displayed_set(actor: u32) -> Option<&'static Set> {
    let manager = EquipmentManager::current()?;
    let EquipmentView::Weapon { class, id, .. } =
        (unsafe { manager.displayed(actor, EquipmentSlot::Weapon) })?
    else {
        return None;
    };
    if class != TYPE.get() {
        return None;
    }
    SETS.iter()
        .copied()
        .find(|s| s.armament.equipment == id)
        .or_else(|| unsafe { resolve(actor) }.map(|binding| binding.set))
}

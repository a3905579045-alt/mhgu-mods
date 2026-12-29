//! GU workshop options and runtime customization for Tarnished weapons.
use crate::{
    armament::{ASH_BYTE, ASHES, AshOfWar, WeaponCategory, ash_for},
    bleed, equipment, infusion,
};
use core::ffi::c_char;
use mhgu_sdk::{
    sync::Shared,
    weapon::{
        customization::{
            self, CustomParams, CustomizationOption, CustomizationProvider, EffectiveWeaponStats,
            PanelInfo,
        },
        trade::Material,
    },
};

fn bound_ash(category: WeaponCategory, params: CustomParams) -> Option<&'static AshOfWar> {
    ash_for(
        category,
        u16::from_le_bytes([params[ASH_BYTE], params[ASH_BYTE + 1]]),
    )
}

fn with_ash(mut params: CustomParams, id: u16) -> CustomParams {
    params[ASH_BYTE..ASH_BYTE + 2].copy_from_slice(&id.to_le_bytes());
    params
}

pub unsafe fn bound_slot_for_actor(actor: u32, binding: equipment::Binding) -> Option<u8> {
    let params = unsafe { customization::params_for_actor(actor) }?;
    let ash = bound_ash(binding.category, params)?;
    binding.set.graph.ash_slot(ash.id)
}

// Ring buffers keep consecutive panel() queries (main + comparison candidate) from aliasing.
struct RingBuf<const SLOTS: usize, const CAP: usize> {
    next: usize,
    bufs: [[u8; CAP]; SLOTS],
}

impl<const SLOTS: usize, const CAP: usize> RingBuf<SLOTS, CAP> {
    const fn new() -> Self {
        Self {
            next: 0,
            bufs: [[0; CAP]; SLOTS],
        }
    }

    fn write(&mut self, fill: impl FnOnce(&mut dyn FnMut(&[u8]))) -> *const c_char {
        let slot = self.next;
        self.next = (self.next + 1) % SLOTS;
        let buf = &mut self.bufs[slot];
        let mut len = 0usize;
        let mut push = |bytes: &[u8]| {
            let room = buf.len().saturating_sub(1 + len);
            let n = bytes.len().min(room);
            buf[len..len + n].copy_from_slice(&bytes[..n]);
            len += n;
        };
        fill(&mut push);
        buf[len] = 0;
        buf.as_ptr().cast::<c_char>()
    }
}

static PRIMARY_BUF: Shared<RingBuf<4, 96>> = Shared::new(RingBuf::new());
static DETAILS_BUF: Shared<RingBuf<4, 512>> = Shared::new(RingBuf::new());

fn push_u16(mut value: u16, push: &mut dyn FnMut(&[u8])) {
    let mut digits = [0u8; 5];
    let mut i = digits.len();
    loop {
        i -= 1;
        digits[i] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    push(&digits[i..]);
}

fn format_primary(category: WeaponCategory, inf: &'static infusion::Infusion) -> *const c_char {
    PRIMARY_BUF.with(|ring| {
        ring.write(|push| {
            if inf.id == infusion::STANDARD_ID {
                push("武器类型：".as_bytes());
            }
            push(category.label().as_bytes());
            if inf.id != infusion::STANDARD_ID {
                push("｜质变：".as_bytes());
                push(inf.name.as_bytes());
            }
        })
    })
}

fn format_details_suffix(
    category: WeaponCategory,
    inf: &'static infusion::Infusion,
    ash: Option<&'static AshOfWar>,
    bleed_base: Option<u16>,
) -> *const c_char {
    DETAILS_BUF.with(|ring| {
        ring.write(|push| {
            push("武器类型：".as_bytes());
            push(category.label().as_bytes());
            push("\n质变：".as_bytes());
            push(inf.name.as_bytes());
            if inf.art_gauge_bonus {
                push("（狩技积攒×1.2）".as_bytes());
            }
            if let Some(base) = bleed_base {
                push("\n出血基础值：".as_bytes());
                push_u16(base, push);
            }
            push("\n战灰：".as_bytes());
            push(ash.map_or("无", |a| a.name).as_bytes());
        })
    })
}

unsafe extern "C" fn panel(
    equipment_id: u16,
    upgrade: u16,
    params: *const CustomParams,
    out: *mut PanelInfo,
) -> bool {
    if params.is_null() || out.is_null() {
        return false;
    }
    let Some(binding) = equipment::resolve_id(equipment_id) else {
        return false;
    };
    let params = unsafe { *params };
    let ash = bound_ash(binding.category, params);
    let inf = infusion::resolve(params);
    let secondary = ash.map_or(c"战灰：无", |a| a.label);
    let bleed_base = if binding.set.armament.bleed {
        bleed::panel_base(equipment_id, upgrade, params)
    } else {
        None
    };
    unsafe {
        out.write(PanelInfo {
            primary: format_primary(binding.category, inf),
            secondary_label: secondary.as_ptr(),
            secondary_value: -1,
            details_suffix: format_details_suffix(binding.category, inf, ash, bleed_base),
        });
    }
    true
}

unsafe extern "C" fn list_options(
    equipment_id: u16,
    _upgrade: u16,
    params: *const CustomParams,
    out: *mut CustomizationOption,
    capacity: usize,
) -> usize {
    if params.is_null() || out.is_null() || capacity == 0 {
        return 0;
    }
    let Some(binding) = equipment::resolve_id(equipment_id) else {
        return 0;
    };
    let params = unsafe { *params };
    let current_ash = bound_ash(binding.category, params).map_or(0, |a| a.id);
    let current_inf = infusion::resolve(params).id;
    unsafe { out.write(CustomizationOption::section(c"战灰")) };
    let mut count = 1usize;

    for ash in ASHES {
        if !ash.compatible.contains(&binding.category)
            || binding.set.graph.ash_slot(ash.id).is_none()
        {
            continue;
        }
        if count >= capacity {
            break;
        }
        unsafe {
            out.add(count).write(CustomizationOption {
                label: ash.label.as_ptr(),
                zenny: 0,
                materials: [Material::EMPTY; 4],
                next_params: with_ash(params, ash.id),
                active: current_ash == ash.id,
            });
        }
        count += 1;
    }
    if current_ash != 0 && count < capacity {
        unsafe {
            out.add(count).write(CustomizationOption {
                label: c"卸下战灰".as_ptr(),
                zenny: 0,
                materials: [Material::EMPTY; 4],
                next_params: with_ash(params, 0),
                active: false,
            });
        }
        count += 1;
    }

    if count >= capacity {
        return count;
    }
    unsafe { out.add(count).write(CustomizationOption::section(c"质变")) };
    count += 1;
    for inf in infusion::INFUSIONS {
        if count >= capacity {
            break;
        }
        unsafe {
            out.add(count).write(CustomizationOption {
                label: inf.option_label.as_ptr(),
                zenny: 0,
                materials: [Material::EMPTY; 4],
                next_params: infusion::with_infusion(params, inf.id),
                active: current_inf == inf.id,
            });
        }
        count += 1;
    }
    if current_inf != infusion::STANDARD_ID && count < capacity {
        unsafe {
            out.add(count).write(CustomizationOption {
                label: infusion::STANDARD.option_label.as_ptr(),
                zenny: 0,
                materials: [Material::EMPTY; 4],
                next_params: infusion::with_infusion(params, infusion::STANDARD_ID),
                active: false,
            });
        }
        count += 1;
    }
    count
}

unsafe extern "C" fn resolve_stats(
    equipment_id: u16,
    _upgrade: u16,
    params: *const CustomParams,
    stats: *mut EffectiveWeaponStats,
) {
    if params.is_null() || stats.is_null() {
        return;
    }
    let Some(binding) = equipment::resolve_id(equipment_id) else {
        return;
    };
    let inf = infusion::resolve(unsafe { *params });
    infusion::apply(binding.category, inf, unsafe { &mut *stats });
}

pub static PROVIDER: CustomizationProvider = CustomizationProvider {
    panel: Some(panel),
    list_options: Some(list_options),
    resolve_stats: Some(resolve_stats),
};

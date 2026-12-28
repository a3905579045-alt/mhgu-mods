//! Validate species and reserve their layouts before publishing any actor DTI.
use super::{
    Definition, MonsterKind, REGISTRY, Registry,
    custom::{self, Data},
    hunt, icon, index, response, retail,
    rows::Row,
    spawn,
};
use alloc::{ffi::CString, vec::Vec};
use core::ffi::CStr;
use mhgu_sdk::monster::species::{
    ALERTS_FALSE, ALERTS_INHERIT, ALERTS_TRUE, BASE_KIND_COMMON_LARGE,
    BASE_KIND_COMMON_LARGE_NO_TERRAIN, BASE_KIND_NATIVE, ICON_KIND_ATLAS, ICON_KIND_INHERIT,
    ICON_KIND_TEXTURE, LANGUAGE_SLOTS, NAME_KIND_INHERIT, NAME_KIND_LOCALIZED, OnCreate,
    RESOURCE_KIND_CUSTOM, RESOURCE_KIND_NATIVE, SpeciesRegistration,
};

fn template(kind: MonsterKind) -> Result<(MonsterKind, u32), i32> {
    if !kind.is_valid_large() {
        return Err(2);
    }
    let row = retail(kind.get().into()).ok_or(2)?;
    Ok((kind, row))
}

unsafe fn localized_names(
    reg: &SpeciesRegistration,
) -> Result<[Option<CString>; LANGUAGE_SLOTS], i32> {
    let mut names = [const { None }; LANGUAGE_SLOTS];
    for (dst, &ptr) in names.iter_mut().zip(&reg.names) {
        if ptr.is_null() {
            continue;
        }
        let text = unsafe { CStr::from_ptr(ptr) };
        if text.is_empty() || text.to_str().is_err() {
            return Err(2);
        }
        *dst = Some(text.into());
    }
    if names.iter().all(Option::is_none) {
        return Err(2);
    }
    Ok(names)
}

unsafe fn parse(reg: &SpeciesRegistration) -> Result<Data, i32> {
    if reg.keys.is_null() || !reg.id.is_valid_large() {
        return Err(2);
    }
    if retail(reg.id.get().into()).is_some() {
        return Err(1);
    }
    let base_template = match reg.base_kind {
        BASE_KIND_COMMON_LARGE | BASE_KIND_COMMON_LARGE_NO_TERRAIN => None,
        BASE_KIND_NATIVE => Some(template(reg.base_template)?),
        _ => return Err(2),
    };
    let keys = unsafe { &*reg.keys };
    if keys.present[1] & !((1 << 19) - 1) != 0 || keys.present[1] & (1 << 4) != 0 {
        return Err(2);
    }
    let resource_template = match reg.resource_kind {
        RESOURCE_KIND_CUSTOM if keys.present[0] & 1 != 0 => None,
        RESOURCE_KIND_NATIVE => Some(template(reg.resource_template)?),
        _ => return Err(2),
    };
    let can_inherit = base_template.is_some() || resource_template.is_some();
    let names = match reg.name_kind {
        NAME_KIND_INHERIT if can_inherit => None,
        NAME_KIND_LOCALIZED => Some(unsafe { localized_names(reg) }?),
        _ => return Err(2),
    };
    let (icon, texture) = match reg.icon_kind {
        ICON_KIND_INHERIT if can_inherit => (None, None),
        ICON_KIND_ATLAS if reg.icon_tile < 196 => (Some(reg.icon_tile), None),
        ICON_KIND_TEXTURE if !reg.icon_texture.is_null() => {
            let path = unsafe { CStr::from_ptr(reg.icon_texture) };
            let bytes = path.to_bytes();
            if reg.icon_tile < 196
                || reg.icon_tile == u32::MAX
                || !(1..64).contains(&bytes.len())
                || !bytes.is_ascii()
                || bytes.contains(&b'/')
            {
                return Err(2);
            }
            (Some(reg.icon_tile), Some(path))
        }
        _ => return Err(2),
    };

    let points = reg.has_hunter_rank_points.then_some(reg.hunter_rank_points);
    let alerts_hunters = match reg.alerts_mode {
        ALERTS_INHERIT => None,
        ALERTS_FALSE => Some(false),
        ALERTS_TRUE => Some(true),
        _ => return Err(2),
    };

    Ok(Data {
        base_template,
        ignore_terrain: reg.base_kind == BASE_KIND_COMMON_LARGE_NO_TERRAIN,
        resource_template,
        keys: keys.clone(),
        names,
        icon,
        texture,
        points,
        alerts_hunters,
    })
}

enum Layout {
    Native(u32),
    Custom(Row),
}

struct Pending {
    id: MonsterKind,
    layout: Layout,
    actor: spawn::ActorPlan,
    on_create: Option<OnCreate>,
    data: Data,
}

#[derive(Default)]
struct Hooks {
    first: bool,
    callback: bool,
    custom: bool,
    texture: bool,
}

impl Hooks {
    fn install(self) {
        if self.texture {
            icon::install();
        }
        if self.custom {
            custom::install();
        }
        if self.callback {
            spawn::install_init();
        }
        if self.first {
            spawn::install_factory();
            let base = forge::mem::text_addr();
            forge::install_hook!(base, index);
            hunt::install(base);
        }
    }
}

impl Registry {
    fn prepare(
        &self,
        reg: &SpeciesRegistration,
        data: Data,
        pending: &[Pending],
        next: &mut usize,
    ) -> Result<Option<Pending>, i32> {
        if let Some(old) = self.defs.get(&reg.id) {
            let same = old.data == data
                && old.actor.on_create.map(|f| f as usize) == reg.on_create.map(|f| f as usize);
            return if same { Ok(None) } else { Err(1) };
        }
        if data.texture.is_some() {
            let mut used = self
                .defs
                .values()
                .map(|d| &d.data)
                .chain(pending.iter().map(|p| &p.data));
            if used.any(|other| other.texture.is_some() && other.icon == data.icon) {
                return Err(1);
            }
        }
        let layout = if let Some((_, row)) = data.resource_template
            && data.keys.is_empty()
            && data.names.is_none()
            && data.points.is_none()
        {
            Layout::Native(row)
        } else {
            let row = Row::next(*next).ok_or(2)?;
            *next += 1;
            Layout::Custom(row)
        };
        let actor = spawn::ActorPlan::prepare(
            reg.id,
            data.base_template.map(|(_, row)| row),
            data.ignore_terrain,
        )?;
        if pending.iter().any(|p| p.actor.id == actor.id) {
            return Err(1);
        }
        Ok(Some(Pending {
            id: reg.id,
            layout,
            actor,
            on_create: reg.on_create,
            data,
        }))
    }

    fn publish(&mut self, pending: Vec<Pending>) -> Hooks {
        let mut hooks = Hooks {
            first: self.defs.is_empty() && !pending.is_empty(),
            callback: pending.iter().any(|p| p.on_create.is_some())
                && !self.defs.values().any(|d| d.actor.on_create.is_some()),
            ..Hooks::default()
        };
        for entry in pending {
            let Pending {
                id,
                layout,
                actor,
                on_create,
                data,
            } = entry;
            let actor = actor.publish(on_create);
            hooks.texture |= data.texture.is_some();
            hooks.custom |= matches!(layout, Layout::Custom(_))
                || data.base_template.is_none()
                || data.base_template != data.resource_template
                || data.icon.is_some()
                || data.alerts_hunters.is_some();
            let layout = match layout {
                Layout::Native(row) => row,
                Layout::Custom(row) => {
                    self.rows.publish(
                        row,
                        id,
                        data.resource_template.map(|(_, row)| row),
                        &data.keys,
                    );
                    row.layout()
                }
            };
            self.defs.insert(
                id,
                Definition {
                    layout,
                    actor,
                    data,
                    callbacks: response::Callbacks::default(),
                    encounter: [0; 4],
                    credited: false,
                },
            );
        }
        hooks
    }
}

pub(super) unsafe extern "C" fn register(raw: *const SpeciesRegistration) -> i32 {
    let mut failed = 0;
    unsafe { register_many(raw, 1, &mut failed) }
}

pub(super) unsafe extern "C" fn register_many(
    raw: *const SpeciesRegistration,
    count: usize,
    failed: *mut usize,
) -> i32 {
    if !mhgu_sdk::service::on_game_thread()
        || raw.is_null()
        || failed.is_null()
        || !(1..=255 * 16).contains(&count)
    {
        return 2;
    }
    let entries = unsafe { core::slice::from_raw_parts(raw, count) };
    let result = REGISTRY.with(|registry| {
        let mut pending = Vec::with_capacity(count);
        let mut next = registry.rows.len();
        for (i, reg) in entries.iter().enumerate() {
            let plan = unsafe { parse(reg) }
                .and_then(|data| registry.prepare(reg, data, &pending, &mut next));
            if let Some(entry) = plan.map_err(|code| (i, code))? {
                pending.push(entry);
            }
        }
        Ok(registry.publish(pending))
    });
    match result {
        Ok(hooks) => {
            hooks.install();
            crate::monster_rewards::try_activate_pending();
            0
        }
        Err((i, code)) => {
            unsafe { failed.write(i) };
            code
        }
    }
}

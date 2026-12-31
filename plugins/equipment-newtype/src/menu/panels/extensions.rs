//! Resident providers create commands in bounded areas on the GU thread.
use super::*;
use crate::extensions::{Drawing, Extensions};
use core::ffi::c_void;
use equipment_newtype_api::{feature::Text, panel::Region};
use equipment_newtype_core::{
    content::{Model, Table},
    feature::Feature,
    stat::Stats,
    weapon::Weapon,
};
use mhgu_ui::canvas::{Align, Rect};

// The same region reads a local fitting or the received weapon. A teammate
// never falls back to our active hunter's weapon, parameters or stats.
#[derive(Clone, Copy)]
pub(super) struct WeaponView<'a> {
    pub model: Model,
    pub original: &'a str,
    pub name: &'a str,
    pub weapon: &'a Weapon,
    pub stats: &'a Stats,
    pub features: &'a Table<Feature>,
    pub providers: &'a Extensions,
}

impl<'a> WeaponView<'a> {
    pub(super) fn pages(self) -> (crate::features::Pages<'a>, usize) {
        let pages = crate::features::Pages::new(self.weapon);
        let count = pages.len() + self.panels(equipment_newtype_api::panel::PAGE).count();
        (pages, count)
    }

    pub fn local(s: &'a Snapshot, catalog: &'a Catalog, providers: &'a Extensions) -> Option<Self> {
        let original = &catalog
            .equipment
            .get(s.definitions.get(&Slot::Weapon)?)?
            .name;
        Some(Self {
            original,
            name: s.names.get(&Slot::Weapon).unwrap_or(original),
            model: *s.equipment_models.get(&Slot::Weapon)?,
            weapon: &s.weapon,
            stats: &s.weapon_stats,
            features: &s.weapon_features,
            providers,
        })
    }

    pub fn panels(self, position: u32) -> impl Iterator<Item = (&'a Drawing, &'a Feature)> {
        self.providers.panels(self.features, position)
    }
}

struct Context<'a> {
    canvas: &'a mut Canvas,
    bounds: Rect,
    view: WeaponView<'a>,
    feature: &'a Feature,
}

unsafe extern "C" fn get<'a>(ctx: *const c_void, key: Text<'_>) -> Text<'a> {
    let c = unsafe { &*ctx.cast::<Context<'a>>() };
    let value = match key.get() {
        Some("base.name") => Some(c.view.original),
        Some("name") => Some(c.view.name),
        Some(key) => key
            .strip_prefix("feature.")
            .and_then(|field| c.feature.data.get(field)?.as_str()),
        None => None,
    };
    Text::new(value)
}

unsafe extern "C" fn read(ctx: *mut c_void, key: u32, out: *mut i32) -> bool {
    let c = unsafe { &*ctx.cast::<Context>() };
    let bytes = key.to_le_bytes();
    let Ok(tag) = core::str::from_utf8(&bytes) else {
        return false;
    };
    let Some(value) = c.view.weapon.parameters.get(tag) else {
        return false;
    };
    unsafe { out.write(*value) };
    true
}

unsafe extern "C" fn emit(
    ctx: *mut c_void,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: u32,
    size: u32,
    text: *const u8,
    len: u32,
) {
    let c = unsafe { &mut *ctx.cast::<Context>() };
    let Rect(l, t, width, height) = c.bounds;
    if !(0..width).contains(&x) || !(0..height).contains(&y) || w <= 0 || h <= 0 {
        return;
    }
    let r = Rect(l + x, t + y, w.min(width - x), h.min(height - y));
    if size == 0 {
        c.canvas.fill(r, color);
    } else if !text.is_null() && len > 0 && size <= r.3 as u32 && size <= r.2 as u32 {
        let bytes = unsafe { core::slice::from_raw_parts(text, len as usize) };
        if let Ok(label) = core::str::from_utf8(bytes) {
            c.canvas.label(r, size as i32, color, Align::Left, label);
        }
    }
}

impl Drawing {
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas,
        view: WeaponView<'_>,
        feature: &Feature,
        position: u32,
        bounds: Rect,
    ) {
        let model = view.model;
        let Ok(attack) = i16::try_from(*view.stats.get(&Stat::Attack).unwrap_or(&0)) else {
            return;
        };
        let mut context = Context {
            canvas,
            bounds,
            view,
            feature,
        };
        // The borrowed context and both function pointers live through this
        // synchronous call only. Canvas owns the resulting strings.
        let mut area = unsafe {
            Region::new(
                &mut context,
                emit,
                read,
                get,
                position,
                [bounds.2, bounds.3],
                (model.kind, model.row, model.registered),
                attack,
            )
        };
        (self.draw)(&mut area);
    }
}

use super::*;
use equipment_newtype_core::{
    character::{Id, Slot},
    loadout::Snapshot,
    profile::EquipmentSnapshot,
};
use weapon::sharpness::{ID, Sharpness};

pub(super) fn project(edge: Sharpness, w: &mut host::WeaponData) {
    w.level.kire_type = edge.curve;
    w.level.kire_level = edge.level;
    w.sharpness = edge.ends.unwrap_or_default();
}

pub(super) fn rows(out: &mut Vec<Row>, edge: Sharpness, old: Option<Sharpness>) {
    if old.is_some() || edge.ends.is_none() {
        entry(out, "锋利度表", edge.curve, old.map(|v| v.curve));
    }
    if old.is_some() || edge.ends.is_some() {
        let names = ["红", "橙", "黄", "绿", "蓝", "白", "紫"];
        let before = old.map(|v| v.ends.unwrap_or_default());
        for (i, value) in edge.ends.unwrap_or_default().into_iter().enumerate() {
            entry(
                out,
                &format!("{}色锋利度上限", names[i]),
                value,
                before.map(|e| e[i]),
            );
        }
    }
    entry(out, "锋利度等级", edge.level, old.map(|v| v.level));
}

const CHANGE_ROW: i32 = 37;
pub(crate) const CHANGE_HEIGHT: i32 = CHANGE_ROW * 2 + 4;

pub(crate) struct Change<'a> {
    before: Sharpness,
    after: Sharpness,
    snapshot: &'a Snapshot,
}

pub(crate) fn change<'a>(
    id: Id,
    panel: Option<&Panel>,
    next: Option<&'a Snapshot>,
) -> Option<Change<'a>> {
    let next = next?;
    if next.outfit.equipped.get(&Slot::Weapon) != Some(&id) {
        return None;
    }
    let before = panel?.weapon.as_ref()?.sharpness?;
    let after = next.weapon.sharpness?;
    (before != after).then_some(Change {
        before,
        after,
        snapshot: next,
    })
}

impl Change<'_> {
    pub(crate) fn draw(&self, c: &mut Canvas, x: i32, mut y: i32, w: i32, undo: bool) -> i32 {
        for (label, edge) in [
            ("当前", self.before),
            (if undo { "撤销后" } else { "客制后" }, self.after),
        ] {
            c.label(Rect(x, y, 67, CHANGE_ROW), 17, PALE, Left, label);
            bar(
                c,
                effective(edge, self.snapshot),
                Rect(x + 71, y, w - 75, CHANGE_ROW),
            );
            y += CHANGE_ROW;
        }
        rule(c, x, y, w);
        y + 4
    }
}

pub(crate) fn draw(c: &mut Canvas, s: &Snapshot, r: Rect) -> i32 {
    draw_edge(c, s.weapon.sharpness.map(|edge| effective(edge, s)), r)
}

// Only the owner knows the active GU skills. Freeze their effect on the
// displayed gauge without changing the base level GU uses for combat.
pub(crate) fn publish(s: &Snapshot, outfit: &mut EquipmentSnapshot) {
    if let Some(edge) = s.weapon.sharpness
        && let Some(item) = outfit.equipment.get_mut(&Slot::Weapon)
        && let Some(feature) = item.features.get_mut(ID)
    {
        feature.data["level"] = effective(edge, s).level.into();
    }
}

pub(crate) fn draw_edge(c: &mut Canvas, edge: Option<Sharpness>, Rect(x, y, w, h): Rect) -> i32 {
    if !edge.is_some_and(|e| bar(c, e, Rect(x + 91, y, w - 91, h))) {
        return y;
    }
    c.label(Rect(x, y, 84, h), 19, PALE, Left, "锋利度");
    y + h
}

fn effective(mut edge: Sharpness, s: &Snapshot) -> Sharpness {
    let extra = if s.native_skills.contains(&83) {
        2
    } else if s.native_skills.contains(&84) {
        1
    } else {
        0
    };
    edge.level = edge.level.saturating_add(extra).min(12);
    edge
}

fn bar(c: &mut Canvas, edge: Sharpness, Rect(x, y, width, h): Rect) -> bool {
    let Some(ends) = edge.ends.or_else(|| host::sharpness(edge.curve)) else {
        return false;
    };
    let limit = 150 + 25 * u32::from(edge.level);
    let colors = [
        0xffc44339, 0xffe88d34, 0xffe7cf39, 0xff77b33a, 0xff3068dc, 0xfff7f5e6, 0xffac69c4,
    ];
    let top = y + (h - 13) / 2;
    c.fill(Rect(x - 2, top - 2, width + 4, 17), 0xf10a0906);
    let mut prev = 0;
    for (i, end) in ends.into_iter().enumerate() {
        let next = width * u32::from(end).min(limit) as i32 / 450;
        c.fill(Rect(x + prev, top, next - prev, 13), colors[i]);
        prev = next;
    }
    true
}

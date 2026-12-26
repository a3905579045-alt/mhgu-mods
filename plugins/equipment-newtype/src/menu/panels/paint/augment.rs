//! One list for every equipment type. A fitted option previews its reset.
use super::*;
use equipment_newtype_core::weapon::Weapon;

impl Panels {
    pub(super) fn augment(&self, c: &mut Canvas, d: &Data, id: Id) {
        let rows = self.rows.len().clamp(1, PAGE) as i32;
        self.list(
            c,
            d,
            Rect(25, 79, 360, 74 + 53 * rows),
            "装备客制",
            &self.rows,
            self.current.index,
            List::Main,
        );
        if self.stats {
            return;
        }
        let Some(item) = d.save().and_then(|s| s.instances.get(&id)) else {
            return;
        };
        let Some(piece) = d.equipment(id) else { return };
        let Some(row) = self.selected() else { return };
        let offer = row.recipe().and_then(|k| d.catalog.recipes.get(k));
        let changes = self.changes(d.session, d.catalog);
        let pages = changes.len().div_ceil(6);
        let lines = changes.iter().skip(self.detail_page * 6).take(6);
        let bars = self.sharpness_change(d, id);
        let note = self.problem.is_some()
            || self
                .preview
                .as_ref()
                .is_some_and(|p| !p.returned().is_empty());
        let materials = offer.map_or(0, |r| r.cost.materials.len()) as i32;
        let cost_h =
            48 + if materials == 0 {
                0
            } else {
                33 + materials * 30
            } + if note { 36 } else { 0 };
        let count = lines.len() as i32;
        let extra = if pages > 1 { 36 } else { 0 } + if bars.is_some() { 78 } else { 0 };
        let line_h = ((564 - 58 - cost_h - extra) / count.max(1)).clamp(25, 43);
        let h = 58 + count * line_h + extra + cost_h;
        let (x, w) = (917, 321);
        panel(c, Rect(900, 79, 355, h));
        self.icons
            .draw(c, piece.slot, Some(piece), Rect(x, 90, 34, 34), false);
        c.label(
            Rect(x + 44, 88, w - 107, 37),
            21,
            GOLD,
            Left,
            &format!("{} #{id:02}", piece.name),
        );
        c.label(
            Rect(x + w - 62, 88, 62, 37),
            17,
            PALE,
            Right,
            &format!("Lv.{}", item.level),
        );
        let mut y = 133;
        rule(c, x, y, w);
        if pages > 1 {
            keycap(c, x, y + 4, "ZL", true);
            keycap(c, x + w - 40, y + 4, "ZR", true);
            c.label(
                Rect(x + 48, y, w - 96, 36),
                17,
                PALE,
                Center,
                &format!("{}/{}", self.detail_page + 1, pages),
            );
            y += 36;
        }
        let tint = if row.current { RED } else { MINT };
        for text in lines {
            // Align short numeric comparisons without interpreting the label
            // or using displayed values to select a recipe.
            if let Some((left, after)) = text.rsplit_once(" → ")
                && let Some((label, before)) = left.rsplit_once(' ')
                && before.parse::<i32>().is_ok()
                && after.parse::<i32>().is_ok()
            {
                c.label(
                    Rect(x, y, w - 147, line_h),
                    19,
                    WHITE,
                    Left,
                    label.trim_end(),
                );
                c.label(Rect(x + w - 147, y, 55, line_h), 19, WHITE, Right, before);
                c.label(Rect(x + w - 90, y, 34, line_h), 19, GOLD, Center, "→");
                c.label(Rect(x + w - 55, y, 55, line_h), 19, tint, Left, after);
            } else {
                c.label(Rect(x, y, w, line_h), 18, tint, Left, text);
            }
            y += line_h;
            rule(c, x, y, w);
        }
        if let Some((before, next)) = bars {
            for (label, weapon) in [
                ("当前", &before),
                (
                    if row.current {
                        "撤销后"
                    } else {
                        "客制后"
                    },
                    &next.weapon,
                ),
            ] {
                c.label(Rect(x, y, 67, 37), 17, PALE, Left, label);
                details::sharpness_bar(c, weapon, next, Rect(x + 71, y, w - 75, 37));
                y += 37;
            }
            rule(c, x, y, w);
            y += 4;
        }
        if let Some(recipe) = offer {
            self.price(c, x, y + 3, w, recipe);
        } else {
            c.label(Rect(x, y, w, 39), 18, PALE, Left, "没有对应的撤销配方");
        }
    }

    fn sharpness_change<'a>(&'a self, d: &Data, id: Id) -> Option<(Weapon, &'a Snapshot)> {
        let next = self.display.as_ref()?;
        if next.outfit.equipped.get(&Slot::Weapon) != Some(&id) {
            return None;
        }
        let old = d.panel(id)?;
        let key = "melee:sharpness";
        if old.features.get(key)? == next.weapon_features.get(key)? {
            return None;
        }
        let weapon =
            Weapon::resolve(d.equipment(id)?.model?, &old.features, &d.catalog.templates).ok()?;
        Some((weapon, next))
    }
}

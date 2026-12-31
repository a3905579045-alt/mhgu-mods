//! The group picker shows the saved item. A fitted option previews its reset.
use super::*;
use equipment_newtype_core::view::Row;

impl Panels {
    pub(super) fn augment(&self, c: &mut Canvas, d: &Data, id: Id) {
        let rows = self.rows.len().clamp(1, PAGE) as i32;
        let title = self
            .augment_title
            .as_ref()
            .map(|label| format!("装备客制 · {label}"));
        self.list(
            c,
            d,
            Rect(24, 74, 370, 74 + 53 * rows),
            title.as_deref().unwrap_or("装备客制"),
            List::Main,
        );
        if self.stats {
            return;
        }
        if matches!(self.view(), AugmentGroups(_)) {
            self.detail(c, d, id, None, None, Rect(884, 74, 372, 570));
            return;
        }
        let Some(item) = d.save().and_then(|s| s.instances.get(&id)) else {
            return;
        };
        let Some(piece) = d.equipment(id) else { return };
        let Some(row) = self.selected() else { return };
        let cost = row
            .recipe()
            .map(|k| self.game.forge_cost(&d.catalog.recipes[k]));
        let changes = &self.changes;
        let pages = changes.len().div_ceil(6);
        let lines = changes.iter().skip(self.detail_page * 6).take(6);
        let bars = sharpness::change(id, d.panel(id), self.display.as_ref());
        let note = self.problem.is_some()
            || self
                .preview
                .as_ref()
                .is_some_and(|p| !p.returned().is_empty());
        let materials = cost.map_or(0, |cost| cost.materials.len()) as i32;
        let cost_h =
            48 + if materials == 0 {
                0
            } else {
                33 + materials * 30
            } + if note { 36 } else { 0 };
        let count = lines.len() as i32;
        let extra = if pages > 1 { 36 } else { 0 }
            + if bars.is_some() {
                sharpness::CHANGE_HEIGHT
            } else {
                0
            };
        let line_h = ((564 - 58 - cost_h - extra) / count.max(1)).clamp(25, 43);
        let h = 58 + count * line_h + extra + cost_h;
        let (x, w) = (902, 336);
        let right_box = Rect(884, 74, 372, h);
        panel(c, right_box);
        c.gradient(Rect(890, 80, 360, 44), 0x5c46361b, 0x1614110b);
        c.fill(Rect(890, 80, 3, 44), GOLD);
        self.icons
            .draw(c, piece.slot, Some(piece), Rect(x, 85, 34, 34), false);
        c.label(
            Rect(x + 44, 83, w - 107, 37),
            21,
            GOLD,
            Left,
            &format!("{} #{id:02}", piece.name),
        );
        c.label(
            Rect(x + w - 62, 83, 62, 37),
            17,
            PALE,
            Right,
            &armor_badge(item),
        );
        let mut y = 128;
        rule(c, x, y, w);
        if pages > 1 {
            keycap(c, x, y + 4, ZL);
            keycap(c, x + w - 40, y + 4, ZR);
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
        for line in lines {
            if let Row::Change {
                label,
                before,
                after,
            } = line
                && [before, after]
                    .iter()
                    .all(|v| Canvas::lines(v, 55, 19).len() == 1)
            {
                c.label(Rect(x, y, w - 147, line_h), 19, WHITE, Left, label);
                c.label(Rect(x + w - 147, y, 55, line_h), 19, WHITE, Right, before);
                c.label(Rect(x + w - 90, y, 34, line_h), 19, GOLD, Center, "→");
                c.label(Rect(x + w - 55, y, 55, line_h), 19, tint, Left, after);
            } else {
                c.label(Rect(x, y, w, line_h), 18, tint, Left, &line.to_string());
            }
            y += line_h;
            rule(c, x, y, w);
        }
        if let Some(change) = bars {
            y = change.draw(c, x, y, w, row.current);
        }
        if let Some(cost) = cost {
            self.price(c, x, y + 3, w, cost);
        } else {
            c.label(Rect(x, y, w, 39), 18, PALE, Left, "没有对应的撤销配方");
        }
    }
}

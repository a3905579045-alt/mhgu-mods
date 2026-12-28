use super::*;
use equipment_newtype_core::{content::Product, view::Row};

impl Panels {
    fn weapon_categories_grid(&self, c: &mut Canvas, r: Rect, title: &str) {
        let Rect(x, y, w, h) = r;
        let focused = !self.current.on_right;
        panel(c, r);
        header(c, r, title, &format!("{} 类", self.rows.len()));
        if self.rows.is_empty() {
            c.label(
                Rect(x + 10, y + 75, w - 20, 55),
                20,
                PALE,
                Center,
                "暂无可选项目",
            );
            return;
        }
        let cols = 2;
        let rows_count = self.rows.len().div_ceil(cols).max(1) as i32;
        let cell_h = ((h - 68) / rows_count).clamp(44, 64);
        let cell_w = (w - 30) / cols as i32;
        for (i, row) in self.rows.iter().enumerate() {
            let col = (i % cols) as i32;
            let row_idx = (i / cols) as i32;
            let cx = x + 12 + col * (cell_w + 6);
            let cy = y + 58 + row_idx * cell_h;
            let cell = Rect(cx, cy, cell_w, cell_h - 4);
            c.hits.add(cell, Target::Row(i));
            let selected = i == self.current.index;
            if selected {
                self.row_highlight(c, cell);
            } else {
                well(c, cell);
            }
            if let Intent::Go(Craft(category) | Workshop(category, _) | Tree(category)) = row.intent
            {
                self.icons.category(
                    c,
                    category,
                    Rect(cx + 8, cy + (cell_h - 4 - 32) / 2, 32, 32),
                    selected && focused,
                );
            }
            let color = if selected {
                if focused { LIME } else { GOLD }
            } else {
                WHITE
            };
            c.label(
                Rect(cx + 46, cy, cell_w - 92, cell_h - 4),
                18,
                color,
                Left,
                &row.label,
            );
            c.label(
                Rect(cx + cell_w - 46, cy, 38, cell_h - 4),
                15,
                if selected && focused { LIME } else { PALE },
                Right,
                &row.badge,
            );
        }
    }

    pub(super) fn workshop(&self, c: &mut Canvas, d: &Data) {
        if let Modify(id, Operation::Augment) = self.view() {
            self.augment(c, d, id);
            return;
        }
        let title = match self.view() {
            Forge if self.origin == host::SHOP => "装备商店",
            Forge => "铁匠工房",
            Categories(section) => section.title(),
            Workshop(category, operation) => {
                &format!("{} · {}", operation.title(), category.label())
            }
            Modify(_, operation) => operation.title(),
            Traits(_) => "武器特性",
            Craft(category) => &category.product_title(),
            MakeJewels(_) => "生产装饰品",
            _ => "装备",
        };
        let l = Rect(24, 74, 430, 570);
        if self.view() == Categories(Section::Weapons) {
            self.weapon_categories_grid(c, l, title);
        } else {
            self.list(c, d, l, title, List::Main);
        }
        let Some(selected) = self.selected() else {
            return;
        };
        let right = Rect(845, 74, 411, 570);
        if self.view() == Forge {
            return;
        }
        if let Categories(_) = self.view() {
            self.list(c, d, right, &selected.label, List::Secondary);
            return;
        }
        let id = match self.view() {
            Workshop(..) => selected.gear,
            Modify(id, _) | Traits(id) => Some(id),
            _ => d
                .save()
                .and_then(|s| s.outfit.equipped.get(&Slot::Weapon))
                .copied(),
        };
        let Intent::Commit(Command::Forge { recipe, target }) = &selected.intent else {
            if let Some(id) = id {
                self.detail(c, d, id, None, None, right);
            }
            return;
        };
        let Some(offer) = d.catalog.recipes.get(recipe) else {
            return;
        };
        let cost = self.game.forge_cost(offer);
        let name = match &offer.product {
            Product::Craft { equipment } => equipment_name(d.catalog, equipment).to_string(),
            Product::Decorate { jewel } => jewel_name(d.catalog, jewel).to_string(),
            _ => target
                .and_then(|id| d.save()?.instances.get(&id))
                .map_or_else(
                    || selected.label.clone(),
                    |gear| {
                        format!(
                            "{} #{:02}",
                            equipment_name(d.catalog, &gear.equipment),
                            gear.id
                        )
                    },
                ),
        };
        panel(c, right);
        let x = 864;
        let w = 373;
        let mut y = 135;
        let changes = &self.changes;
        if let Product::Decorate { jewel } = &offer.product
            && let Some(gem) = d.jewel(jewel)
        {
            header(c, right, &name, &format!("{} 级孔", gem.level));
            icons::loose_jewel(c, x + 36, y + 30, 78, gem, self.problem.is_none());
            decorations::effects(c, Rect(x + 88, y, w - 92, 60), d.catalog, gem, &[]);
            y += 66;
            // MHW-style owned stock + currently mounted breakdown!
            let idle = d
                .save()
                .and_then(|s| s.decorations.get(jewel))
                .copied()
                .unwrap_or(0);
            let mounted = d.save().map_or(0, |s| mounted_jewel_count(s, jewel));
            field(
                c,
                Rect(x, y, w, 30),
                "持有数",
                &format!("空闲 {idle}  ·  已镶 {mounted}"),
                if idle + mounted > 0 { MINT } else { PALE },
            );
            y += 34;
            // Show the jewel's skill description right inside the crafting panel.
            let space = if self.problem.is_some() { 114 } else { 80 };
            let price_top =
                (right.1 + right.3 - space - 30 * cost.materials.len() as i32).clamp(y + 10, 476);
            let desc_h = (price_top - y - 10).min(126);
            if desc_h >= 46 {
                well(c, Rect(x, y, w, desc_h));
                let mut dy = y + 8;
                for (stat, &n) in &gem.stats {
                    if let Stat::Skill(key) = stat
                        && let Some(skill) = d.catalog.skills.get(key)
                        && let Some(reward) = skill.levels.get(&(n as u16))
                    {
                        for line in Canvas::lines(&reward.description, w - 20, 16) {
                            if dy + 20 > y + desc_h - 4 {
                                break;
                            }
                            c.label(Rect(x + 10, dy, w - 20, 20), 16, WHITE, Left, line);
                            dy += 20;
                        }
                    }
                }
            }
            self.price(c, x, price_top, w, cost);
            return;
        } else {
            header(c, right, &name, "");
            let title = match &offer.product {
                Product::UpgradeArmor { level, .. } => &format!("强化  Lv.{level} → {}", level + 1),
                _ => "装备详情",
            };
            heading(c, x, y, w, title);
            if changes.len() > 6 {
                keycap(c, x + 211, y, ZL);
                keycap(c, x + 339, y, ZR);
                c.label(
                    Rect(x + 247, y, 88, 26),
                    17,
                    PALE,
                    Center,
                    &format!("{}/{}", self.detail_page + 1, changes.len().div_ceil(6)),
                );
            }
            y += 38;
            for line in changes.iter().skip(self.detail_page * 6).take(6) {
                if let Row::Change {
                    label,
                    before,
                    after,
                } = line
                    && [before, after]
                        .iter()
                        .all(|v| Canvas::lines(v, 70, 18).len() == 1)
                {
                    c.label(Rect(x, y, w - 166, 31), 18, WHITE, Left, label);
                    c.label(Rect(x + w - 166, y, 66, 31), 18, DIM, Right, before);
                    c.label(Rect(x + w - 98, y, 30, 31), 17, GOLD, Center, "→");
                    c.label(Rect(x + w - 66, y, 66, 31), 18, MINT, Left, after);
                } else {
                    c.label(Rect(x, y, w, 31), 18, WHITE, Left, &line.to_string());
                }
                y += 32;
                rule(c, x, y, w);
            }
        }
        self.price(c, x, y + 7, w, cost);
    }
}

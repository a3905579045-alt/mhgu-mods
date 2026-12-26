use super::*;
use equipment_newtype_core::content::Product;

impl Panels {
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
            MakeJewels => "生产装饰品",
            _ => "装备",
        };
        let l = Rect(24, 74, 430, 570);
        self.list(c, d, l, title, &self.rows, self.current.index, List::Main);
        let Some(selected) = self.selected() else {
            return;
        };
        let right = Rect(845, 74, 411, 570);
        if self.view() == Forge {
            return;
        }
        if let Categories(_) = self.view() {
            self.list(
                c,
                d,
                right,
                &selected.label,
                &self.category_rows,
                self.current.right_index,
                List::Secondary,
            );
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
                self.detail(c, d, id, None, right);
            }
            return;
        };
        let Some(offer) = d.catalog.recipes.get(recipe) else {
            return;
        };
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
        header(c, right, &name, "");
        let x = 864;
        let w = 373;
        let mut y = 137;
        let changes = self.changes(d.session, d.catalog);
        if let Product::Decorate { jewel } = &offer.product
            && let Some(gem) = d.jewel(jewel)
        {
            icons::jewel(c, x + 36, y + 32, 81, None, Some(gem));
            c.label(
                Rect(x + 91, y, w - 98, 64),
                21,
                LIME,
                Left,
                &jewel_skill(d.catalog, gem),
            );
            y += 77;
        } else {
            let title = match &offer.product {
                Product::UpgradeArmor { level, .. } => &format!("强化  Lv.{level} → {}", level + 1),
                _ => "装备详情",
            };
            heading(c, x, y, w, title);
            if changes.len() > 6 {
                keycap(c, x + 211, y, "ZL", true);
                keycap(c, x + 339, y, "ZR", true);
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
                c.label(Rect(x, y, w, 31), 18, WHITE, Left, &line.to_string());
                y += 32;
                rule(c, x, y, w);
            }
        }
        if let Some(reason) = &self.problem {
            c.label(Rect(x, y + 4, w, 36), 18, RED, Left, error_text(reason));
            y += 44;
        }
        heading(c, x, y + 7, w, "所需素材");
        y += 43;
        for (&item, &amount) in &offer.cost.materials {
            let have = host::stock(item);
            field(
                c,
                Rect(x, y, w, 32),
                &material(item),
                &format!("{have} / {amount}"),
                if have < amount { RED } else { WHITE },
            );
            y += 32;
        }
        field(
            c,
            Rect(x, y, w, 34),
            "费用",
            &format!("{} z", offer.cost.money),
            if host::balance() < offer.cost.money {
                RED
            } else {
                GOLD
            },
        );
        if let Some(p) = &self.preview
            && !p.returned().is_empty()
        {
            c.label(
                Rect(x, y + 38, w, 32),
                17,
                GOLD,
                Left,
                &format!("退还 {} 颗装饰品", p.returned().len()),
            );
        }
    }
}

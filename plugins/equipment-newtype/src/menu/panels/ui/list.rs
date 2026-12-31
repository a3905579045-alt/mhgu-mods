use super::*;

impl Model {
    pub(super) fn list(&self, c: &mut Canvas, d: &Data, r: Rect, title: &str, role: List<'_>) {
        let (rows, index, focused) = match role {
            List::Main => (
                self.rows.as_slice(),
                self.current.index,
                !self.current.on_right,
            ),
            List::Secondary => (
                self.category_rows(),
                self.current.right_index,
                self.current.on_right,
            ),
            List::Context(rows, index) => (rows, index, false),
        };
        let Rect(x, y, w, h) = r;
        panel(c, r);
        header(c, r, title, &page(index, rows.len()));
        if focused && rows.len() > PAGE {
            key_target(c, Rect(x + w - 94, y + 7, 78, 40), PAGE_KEYS);
        }
        if rows.is_empty() {
            c.label(
                Rect(x + 10, y + 75, w - 20, 55),
                20,
                PALE,
                Center,
                match self.view() {
                    Stock => "暂无剩余装饰品",
                    Sets => "尚未登记组合",
                    Replace => "没有可更换的装备",
                    Categories(Section::Owned(Operation::Augment))
                    | Modify(_, Operation::Augment) => "暂无适用客制",
                    Traits(_) => "没有专属特性",
                    _ => "暂无可选项目",
                },
            );
            return;
        }
        let augment = matches!(
            self.view(),
            Modify(_, Operation::Augment) | AugmentGroups(_)
        );
        let line = if augment { 53 } else { (h - 62) / PAGE as i32 };
        let first = index / PAGE * PAGE;
        let scrollable = rows.len() > PAGE;
        let inset_r = if scrollable { 28 } else { 24 };
        let mut ready = workshop::affordability(&self.game, d.session);
        for (j, row) in rows.iter().enumerate().skip(first).take(PAGE) {
            let y = y + 56 + (j - first) as i32 * line;
            let selected = j == index && (focused || !matches!(role, List::Secondary));
            let r = Rect(x + 12, y, w - inset_r, line - 1);
            match role {
                List::Main => c.hits.add(r, Target::Row(j)),
                List::Secondary => c.hits.add(r, Target::Secondary(j)),
                List::Context(..) => {}
            }
            rule(c, x + 12, y + line - 1, w - inset_r);
            if selected && matches!(role, List::Main) {
                self.row_highlight(c, r);
                if self.view() == Replace && self.shows_source(self.part_index()) {
                    marker(c, x + 12, y + line / 2, MINT);
                }
            } else if selected && focused {
                active(c, r);
            } else if (j - first) % 2 == 1 {
                c.fill(r, ROW_ALT);
            }
            let offer = production(row, d.catalog);
            let available = offer.is_none_or(&mut ready);
            let color = if row.disabled || !available {
                DIM
            } else if selected {
                if focused { LIME } else { GOLD }
            } else {
                WHITE
            };
            let mut tx = x + 25;
            if self.view() == Sets || self.view() == SetMenu {
                c.label(
                    Rect(tx, y, 34, line),
                    17,
                    GOLD,
                    Left,
                    &format!("{:02}", j + 1),
                );
                tx += 37;
            }
            if let Some(jewel) = row.jewel.as_ref().and_then(|k| d.jewel(k)) {
                icons::loose_jewel(c, tx + 22, y + line / 2, 62, jewel, available);
                tx += 56;
            } else if matches!(self.view(), Categories(_))
                && let Intent::Go(Craft(category) | Workshop(category, _) | Tree(category)) =
                    row.intent
            {
                self.icons.category(
                    c,
                    category,
                    Rect(tx, y + line / 2 - 20, 40, 40),
                    selected && focused,
                );
                tx += 52;
            } else if let Some(piece) =
                row.gear
                    .and_then(|id| d.equipment(id))
                    .or_else(|| match &offer?.product {
                        Product::Craft { equipment } => d.catalog.equipment.get(equipment),
                        _ => None,
                    })
            {
                self.icons.item(
                    c,
                    piece,
                    Rect(tx, y + line / 2 - 20, 40, 40),
                    selected && focused,
                    available,
                );
                tx += 52;
            }
            // Keep the instance number out of the name's ellipsis. The
            // narrow replacement panel must distinguish two identical pieces.
            if matches!(
                self.view(),
                Workshop(..) | Replace | Categories(Section::Owned(_))
            ) && let Some(id) = row.gear
            {
                let number = format!("#{id:02}");
                let width = (number.len() as i32 * 11).max(48);
                let right = x + w - 22 - width;
                c.label(
                    Rect(tx, y, right - tx - 5, line),
                    20,
                    color,
                    Left,
                    &row.label,
                );
                c.label(Rect(right, y + 7, width, 29), 18, color, Right, &number);
                let (badge, tint) = if row.current {
                    ("当前", MINT)
                } else {
                    (row.badge.as_str(), PALE)
                };
                c.label(Rect(right, y + 35, width, 29), 17, tint, Right, badge);
                continue;
            }
            if matches!(self.view(), AugmentGroups(_)) {
                c.label(Rect(tx, y, w - 196, line), 20, color, Left, &row.label);
                c.label(Rect(x + w - 171, y, 120, line), 18, MINT, Right, &row.badge);
                c.label(Rect(x + w - 48, y, 26, line), 18, GOLD, Center, "→");
                continue;
            }
            let price;
            let badge = if row.current {
                if augment { "已客制" } else { "当前" }
            } else if !augment && let Some(key) = row.recipe() {
                price = format!("{} z", self.game.forge_cost(&d.catalog.recipes[key]).money);
                &price
            } else {
                row.badge.as_str()
            };
            let gap = if badge.is_empty() {
                0
            } else if augment || badge.len() < 7 {
                68
            } else {
                101
            };
            c.label(
                Rect(tx, y, x + w - 22 - tx - gap, line),
                20,
                color,
                Left,
                &row.label,
            );
            if gap > 0 {
                c.label(
                    Rect(x + w - gap - 22, y, gap, line),
                    17,
                    if !available {
                        DIM
                    } else if row.current {
                        MINT
                    } else {
                        PALE
                    },
                    Right,
                    badge,
                );
            }
        }
        if scrollable {
            scrollbar(
                c,
                Rect(x + w - 10, y + 56, 3, line * PAGE as i32),
                first,
                PAGE,
                rows.len(),
            );
        }
    }
}

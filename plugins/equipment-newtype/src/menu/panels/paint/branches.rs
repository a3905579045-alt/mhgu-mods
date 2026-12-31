//! Draw only the visible lanes. All links and actionable routes come from
//! the same recipe graph, including routes that share a destination.
use super::*;
use crate::menu::panels::tree::{COLUMNS, LANES};
use equipment_newtype_core::view::tree::Node;

const STEP: i32 = 79;
const LINE: i32 = 83;
const FIRST: i32 = 286;
const TOP: i32 = 132;

fn connect(c: &mut Canvas, (x, y): (i32, i32), (u, v): (i32, i32), bounds: Rect, lit: bool) {
    let Rect(left, top, width, height) = bounds;
    let right = left + width;
    let bottom = top + height;
    let color = if lit { LIME } else { 0xff887654 };
    let weight = if lit { 3 } else { 2 };
    let bend = x + STEP / 2;
    let h = |a: i32, b: i32, y: i32, c: &mut Canvas| {
        if (top..bottom).contains(&y) {
            let a = a.max(left);
            let w = b.min(right) - a;
            if w > 0 {
                c.fill(Rect(a, y - 2, w, weight + 2), 0xa0060503);
                c.fill(Rect(a, y - 1, w, weight), color);
            }
        }
    };
    h(x + 20, bend + 1, y, c);
    if (left..right).contains(&bend) {
        let start = y.min(v).max(top);
        let len = y.max(v).min(bottom - 1) - start + 1;
        if len > 0 {
            c.fill(Rect(bend - 2, start, weight + 2, len), 0xa0060503);
            c.fill(Rect(bend - 1, start, weight, len), color);
        }
    }
    h(bend, u - 21, v, c);
    if (left..right).contains(&(u - 24)) && (top..bottom).contains(&v) {
        let x = (u - 26) as f32;
        let y = v as f32;
        c.path(
            &[[x - 5., y - 5.], [x + 2., y], [x - 5., y + 5.]],
            color,
            0.,
            true,
        );
    }
}

impl Panels {
    pub(super) fn branches(&self, c: &mut Canvas, d: &Data, category: Category) {
        let tree = &self.tree;
        let graph = &tree.graph;
        // The frame stays aligned with the detail pane even for a two-node tree.
        let r = Rect(24, 74, 789, 570);
        let Rect(_, _, width, h) = r;
        panel(c, r);
        let (title, slot) = match category {
            Category::Part(Slot::Charm) => ("护石树".into(), Slot::Charm),
            _ => (format!("武器树 · {}", category.label()), Slot::Weapon),
        };
        header(c, r, &title, "");
        let Some(selected) = graph.nodes.get(self.current.index) else {
            c.label(
                Rect(40, 136, width - 32, 60),
                20,
                PALE,
                Center,
                "暂无可选项目",
            );
            return;
        };
        let equipped = d.save().and_then(|s| s.outfit.equipped.get(&slot));
        ownership_legend(c, r, true);
        let xy = |node: &Node| {
            (
                FIRST + (node.column as i32 - tree.first_col as i32) * STEP,
                TOP + (node.row as i32 - tree.first_row as i32) * LINE + LINE / 2,
            )
        };
        // Subtle alternating vertical tier lanes matching MHW's Weapon Tree columns.
        for col in 0..COLUMNS {
            if col % 2 == 1 {
                let cx = FIRST + col as i32 * STEP - STEP / 2;
                c.fill(Rect(cx, TOP, STEP, h - 72), 0x10d8c490);
            }
        }
        let lanes = graph
            .rows
            .iter()
            .enumerate()
            .skip(tree.first_row)
            .take(LANES);
        for (j, row) in lanes.clone() {
            let y = TOP + (j - tree.first_row) as i32 * LINE;
            let active_row = j == selected.row;
            if active_row {
                c.gradient(Rect(36, y, width - 24, LINE - 2), 0xe34c4d21, 0x33484b21);
                c.fill(Rect(36, y, 3, LINE - 2), LIME);
                marker(c, 42, y + LINE / 2, LIME);
            } else if (j - tree.first_row) % 2 == 1 {
                c.fill(Rect(36, y, 204, LINE - 2), ROW_ALT);
            }
            let first = &d.catalog.equipment[&graph.nodes[row[0]].equipment];
            let label = &d.catalog.groups[&first.group].name;
            c.label(
                Rect(53, y, 181, LINE - 2),
                19,
                if active_row { LIME } else { WHITE },
                Left,
                label,
            );
            rule(c, 37, y + LINE - 2, width - 26);
        }
        c.fill(Rect(241, 133, 1, h - 73), HAIR);
        let bounds = Rect(244, TOP, width - 231, h - 67);
        for (i, j) in graph.links(tree.first_row..tree.first_row + LANES) {
            connect(c, xy(&graph.nodes[i]), xy(&graph.nodes[j]), bounds, false);
        }
        let mut cur = self.current.index;
        let mut from = tree.selected(selected).and_then(|(r, _)| r.from);
        while let Some(i) = from {
            connect(c, xy(&graph.nodes[i]), xy(&graph.nodes[cur]), bounds, true);
            cur = i;
            from = graph.nodes[cur].routes.iter().find_map(|r| r.from);
        }
        let mut ready_to_make = workshop::affordability(&self.game, d.session);
        for (_, lane) in lanes {
            for &i in lane {
                let node = &graph.nodes[i];
                if !(tree.first_col..tree.first_col + COLUMNS).contains(&node.column) {
                    continue;
                }
                let (x, y) = xy(node);
                let current = i == self.current.index;
                let piece = &d.catalog.equipment[&node.equipment];
                let held = &tree.owned[i];
                let has_direct = node.routes.iter().any(|route| route.from.is_none());
                let direct_ready = node.routes.iter().any(|route| {
                    route.from.is_none()
                        && d.catalog
                            .recipes
                            .get(&route.recipe)
                            .is_some_and(&mut ready_to_make)
                });
                let ready = direct_ready
                    || node.routes.iter().any(|route| {
                        let Some(parent) = route.from else {
                            return false;
                        };
                        !tree.owned[parent].is_empty()
                            && d.catalog
                                .recipes
                                .get(&route.recipe)
                                .is_some_and(&mut ready_to_make)
                    });
                c.hits.add(Rect(x - 32, y - 32, 64, 64), Target::Row(i));
                let rect = Rect(x - 21, y - 21, 42, 42);
                if current {
                    c.fill(Rect(x - 26, y - 26, 52, 52), 0x7ca8b944);
                    c.border(Rect(x - 24, y - 24, 48, 48), LIME, 2.);
                } else if ready {
                    c.border(Rect(x - 23, y - 23, 46, 46), 0x70c7ae6e, 1.);
                }
                self.icons.item(c, piece, rect, current, ready);
                if has_direct {
                    icons::forge_hammer(c, x - 24, y + 6, 17, direct_ready);
                }
                if !held.is_empty() {
                    icons::status_badge(
                        c,
                        x + 18,
                        y - 18,
                        equipped.is_some_and(|e| held.contains(e)),
                    );
                }
            }
        }
        if graph.columns > COLUMNS {
            let w = (width - 231) as usize;
            c.fill(
                Rect(
                    244 + (w * tree.first_col / graph.columns) as i32,
                    74 + h - 10,
                    (w * COLUMNS / graph.columns).max(6) as i32,
                    3,
                ),
                GOLD,
            );
        }
        if graph.rows.len() > LANES {
            let n = graph.rows.len();
            let track = (h - 80) as usize;
            c.fill(
                Rect(
                    24 + width - 10,
                    134 + (track * tree.first_row / n) as i32,
                    3,
                    (track * LANES / n).max(6) as i32,
                ),
                GOLD,
            );
        }
        self.branch_detail(c, d, Rect(845, 74, 411, 570));
    }

    // The shop and tree must use the same fitted weapon, including when
    // the recipe is unaffordable. Only the tree has a source selector.
    pub(super) fn forge_weapon_detail(
        &self,
        c: &mut Canvas,
        d: &Data,
        piece: &Definition,
        s: &Snapshot,
        compare_stats: Option<&Stats>,
        Rect(x, _, w, _): Rect,
    ) -> i32 {
        let (x, w) = (x + 19, w - 38);
        let y = details::attack_compare(
            c,
            &s.weapon_stats,
            compare_stats,
            s.weapon.offhand.as_ref(),
            Rect(x, 133, w, 28),
        );
        let y = sharpness::draw(c, s, Rect(x, y, w, 29));
        let y = self.weapon_summary(c, s, equipment_newtype_api::panel::TREE, Rect(x, y, w, 28));
        let item = self
            .preview
            .as_ref()
            .and_then(|p| p.edited(p.item()?.0))
            .or_else(|| d.save()?.instances.get(&self.inspected_copy()?));
        let mut holes = s
            .weapon_stats
            .iter()
            .filter_map(|(key, &cap)| match key {
                Stat::SocketLevel(id) if cap > 0 => Some((*id, cap as u16)),
                _ => None,
            })
            .peekable();
        if holes.peek().is_some() {
            c.label(Rect(x, y + 2, 100, 43), 19, PALE, Left, "镶嵌槽");
            for (j, (id, cap)) in holes.take(3).enumerate() {
                let stone = item
                    .and_then(|it| it.sockets.get(&id))
                    .and_then(|key| d.jewel(key))
                    .filter(|gem| piece.accepts_jewel(id, cap, gem));
                icons::socket(c, x + w - 121 + j as i32 * 49, y + 23, 43, cap, stone);
            }
            rule(c, x, y + 46, w);
        }
        if let Some((id, n)) = s.weapon_stats.iter().find_map(|(stat, &n)| match stat {
            Stat::Skill(id) if n != 0 => Some((id, n)),
            _ => None,
        }) {
            field(
                c,
                Rect(x, y + 49, w, 28),
                skill_name(d.catalog, id),
                &format!("{n:+}"),
                MINT,
            );
            y + 80
        } else {
            y + 49
        }
    }

    pub(super) fn branch_detail(&self, c: &mut Canvas, d: &Data, r: Rect) {
        let tree = &self.tree;
        let i = self.current.index;
        let Some(node) = tree.graph.nodes.get(i) else {
            return;
        };
        panel(c, r);
        let piece = &d.catalog.equipment[&node.equipment];
        header(c, r, &piece.name, "");
        let x = r.0 + 19;
        let w = r.2 - 38;
        let mut source_y = 326;
        if piece.slot == Slot::Charm {
            let stats = self
                .preview
                .as_ref()
                .and_then(Preview::item)
                .map_or(&piece.stats, |(_, panel)| &panel.stats);
            let previous = self
                .inspected_copy()
                .and_then(|id| d.panel(id))
                .map(|p| &p.stats);
            smithy_skills(c, d, stats, previous, Rect(x, 133, w, source_y - 143));
        } else if let Some(s) = self.display.as_ref() {
            // Compare against derivation source if deriving, else currently equipped weapon.
            let compare_stats = tree
                .selected(node)
                .and_then(|(route, target)| {
                    if let Some(id) = target {
                        d.panel(id).map(|p| &p.stats)
                    } else if let Some(from) = route.from {
                        Some(&d.catalog.equipment[&tree.graph.nodes[from].equipment].stats)
                    } else {
                        d.session.snapshot().map(|snap| &snap.weapon_stats)
                    }
                })
                .or_else(|| d.session.snapshot().map(|snap| &snap.weapon_stats));
            source_y = source_y.max(self.forge_weapon_detail(c, d, piece, s, compare_stats, r));
        }
        let selected = tree.selected(node);
        let (label, color) = match selected {
            Some((route, target)) => {
                if let Some(from) = route.from {
                    let p = &tree.graph.nodes[from];
                    let before = equipment_name(d.catalog, &p.equipment);
                    match target {
                        Some(id) => (format!("派生  {before} #{id:02}"), LIME),
                        None => (format!("需要  {before}"), PALE),
                    }
                } else {
                    ("直接生产".into(), LIME)
                }
            }
            None if !tree.owned[i].is_empty() => (format!("持有  ×{}", tree.owned[i].len()), MINT),
            None => ("起始装备".into(), PALE),
        };
        let route_box = Rect(x, source_y, w, 44);
        well(c, route_box);
        let switchable = tree.has_options() && !self.stats;
        if switchable {
            c.border(route_box, 0x90c8ae70, 1.1);
            keycap(c, x + 6, source_y + 8, ZL);
            keycap(c, x + w - 38, source_y + 8, ZR);
        }
        let inset = if switchable { 42 } else { 8 };
        let counter_w = if switchable { 38 } else { 0 };
        c.label(
            Rect(x + inset, source_y, w - 2 * inset - counter_w, 44),
            18,
            if self.problem.is_some() { DIM } else { color },
            Center,
            &label,
        );
        if switchable {
            c.label(
                Rect(x + w - inset - counter_w, source_y, counter_w, 44),
                15,
                PALE,
                Right,
                &format!("{}/{}", tree.choice + 1, tree.choice_count()),
            );
        }
        let Some((route, _)) = selected else { return };
        let Some(recipe) = d.catalog.recipes.get(&route.recipe) else {
            return;
        };
        self.price(c, x, source_y + 54, w, self.game.forge_cost(recipe));
    }
}

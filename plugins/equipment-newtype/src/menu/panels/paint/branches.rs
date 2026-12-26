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
            c.fill(Rect(a, y - 1, b.min(right) - a, weight), color);
        }
    };
    h(x + 20, bend + 1, y, c);
    if (left..right).contains(&bend) {
        let start = y.min(v).max(top);
        c.fill(
            Rect(bend - 1, start, weight, y.max(v).min(bottom) - start + 1),
            color,
        );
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
        ownership_legend(c, r);
        let xy = |node: &Node| {
            (
                FIRST + (node.column as i32 - tree.first_col as i32) * STEP,
                TOP + (node.row as i32 - tree.first_row as i32) * LINE + LINE / 2,
            )
        };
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
                marker(c, 39, y + LINE / 2, LIME);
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
        let mut path = Vec::new();
        let mut cur = self.current.index;
        let mut from = tree.selected(selected).and_then(|(r, _)| r.from);
        while let Some(i) = from.or_else(|| graph.nodes[cur].routes.iter().find_map(|r| r.from)) {
            path.push((i, cur));
            cur = i;
            from = None;
        }
        for node in &graph.nodes {
            for &child in &node.children {
                connect(c, xy(node), xy(&graph.nodes[child]), bounds, false);
            }
        }
        for (i, j) in path {
            connect(c, xy(&graph.nodes[i]), xy(&graph.nodes[j]), bounds, true);
        }
        let mut ready_to_make = affordability();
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
                let ready = node.routes.iter().any(|route| {
                    let source = route
                        .from
                        .is_none_or(|parent| !tree.owned[parent].is_empty());
                    source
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
                }
                self.icons.draw(c, slot, Some(piece), rect, current);
                if !ready && held.is_empty() {
                    c.fill(Rect(x - 19, y - 19, 38, 38), 0xa0050403);
                }
                if !held.is_empty() {
                    marker(
                        c,
                        x + 18,
                        y - 18,
                        if equipped.is_some_and(|e| held.contains(e)) {
                            GOLD
                        } else {
                            MINT
                        },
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
        let mut source_y = 350;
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
            let y = details::attack(
                c,
                &s.weapon_stats,
                s.weapon.offhand.as_ref(),
                Rect(x, 133, w, 28),
            );
            let y = sharpness::draw(c, s, Rect(x, y, w, 29));
            let y =
                self.weapon_summary(c, s, equipment_newtype_api::panel::TREE, Rect(x, y, w, 28));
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
                        .and_then(|key| d.jewel(key));
                    icons::jewel(c, x + w - 121 + j as i32 * 49, y + 23, 43, Some(cap), stone);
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
                source_y = source_y.max(y + 80);
            } else {
                source_y = source_y.max(y + 49);
            }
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
        c.fill(Rect(x, source_y, w, 44), 0xba0c0b07);
        if tree.has_options() {
            keycap(c, x + 5, source_y + 8, ZL);
            keycap(c, x + w - 37, source_y + 8, ZR);
        }
        let inset = if tree.has_options() { 40 } else { 7 };
        c.label(
            Rect(x + inset, source_y, w - 2 * inset, 44),
            19,
            color,
            Center,
            &label,
        );
        let Some((route, _)) = selected else { return };
        let Some(recipe) = d.catalog.recipes.get(&route.recipe) else {
            return;
        };
        self.price(c, x, source_y + 54, w, recipe);
    }
}

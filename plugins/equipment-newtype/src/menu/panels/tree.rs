//! Bind the recipe graph to this hunter. Node indices are never payment targets.
use super::*;
use alloc::collections::BTreeMap;
use equipment_newtype_core::view::tree::{EquipmentTree, Node, Route};

pub(super) const COLUMNS: usize = 7;
pub(super) const LANES: usize = 6;

#[derive(Default)]
pub(super) struct State {
    pub graph: EquipmentTree,
    pub owned: Vec<Vec<Id>>,
    // (incoming recipe, particular source instance). A missing instance on
    // a derivation is useful for inspection, but can never authorize a trade.
    choices: Vec<(usize, Option<Id>)>,
    pub(super) choice: usize,
    // Do not let a short lane pull later vertical moves into another column.
    column: usize,
    pub first_row: usize,
    pub first_col: usize,
}

impl State {
    pub fn has_options(&self) -> bool {
        self.choices.len() > 1
    }

    pub fn selected<'a>(&self, node: &'a Node) -> Option<(&'a Route, Option<Id>)> {
        let &(route, target) = self.choices.get(self.choice)?;
        Some((&node.routes[route], target))
    }

    pub fn action(&self, node: &Node) -> &'static str {
        match self.selected(node).and_then(|(r, _)| r.from) {
            None => "生产",
            Some(_) => "派生",
        }
    }

    pub(super) fn production(&mut self, recipe: &str) -> Option<usize> {
        let (index, route) = self
            .graph
            .nodes
            .iter()
            .enumerate()
            .find_map(|(index, node)| {
                node.routes
                    .iter()
                    .position(|r| r.from.is_none() && r.recipe == recipe)
                    .map(|route| (index, route))
            })?;
        self.point(index);
        self.choice = self
            .choices
            .iter()
            .position(|item| *item == (route, None))?;
        Some(index)
    }

    pub(super) fn point(&mut self, index: usize) {
        self.column = self.graph.nodes[index].column;
        self.focus(index);
    }

    fn focus(&mut self, index: usize) {
        let node = &self.graph.nodes[index];
        self.first_row = window(self.first_row, node.row, LANES);
        self.first_col = window(self.first_col, node.column, COLUMNS);
        self.choices.clear();
        // Direct production first, then owned sources, then missing prerequisites.
        for (j, route) in node.routes.iter().enumerate() {
            if route.from.is_none() {
                self.choices.push((j, None));
            }
        }
        let mut missing = Vec::new();
        for (j, route) in node.routes.iter().enumerate() {
            let Some(from) = route.from else { continue };
            if self.owned[from].is_empty() {
                missing.push((j, None));
            } else {
                self.choices
                    .extend(self.owned[from].iter().map(|&id| (j, Some(id))));
            }
        }
        self.choices.extend(missing);
        self.choice = 0;
    }

    // Keep the source and target together when both fit. Pointer hover
    // must never move the icon out from under the pointer.
    fn reveal_source(&mut self, index: usize) {
        let node = &self.graph.nodes[index];
        let Some(i) = self.selected(node).and_then(|(route, _)| route.from) else {
            return;
        };
        let source = &self.graph.nodes[i];
        if source.row.abs_diff(node.row) < LANES {
            self.first_row = window(self.first_row, source.row, LANES);
        }
        if source.column.abs_diff(node.column) < COLUMNS {
            self.first_col = window(self.first_col, source.column, COLUMNS);
        }
    }
}

fn window(first: usize, selected: usize, visible: usize) -> usize {
    first
        .min(selected)
        .max((selected + 1).saturating_sub(visible))
}

impl Panels {
    pub(super) fn tree_rows(
        &mut self,
        save: &Save,
        catalog: &Catalog,
        category: Category,
        first: bool,
    ) -> Result<Vec<Entry>> {
        if first {
            self.tree = tree::State::default();
            self.tree.graph = EquipmentTree::build(catalog, |piece| {
                Category::of(piece) == category && rows::available(piece)
            })?;
        }
        // A completed transaction changes ownership, not the recipe graph.
        let graph = &self.tree.graph;
        let mut owned = vec![Vec::new(); graph.nodes.len()];
        let ids: BTreeMap<_, _> = graph
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (node.equipment.as_str(), i))
            .collect();
        for (&id, item) in &save.instances {
            if let Some(&i) = ids.get(item.equipment.as_str()) {
                owned[i].push(id);
            }
        }
        let rows: Vec<_> = if first {
            self.current.index = graph
                .rows
                .iter()
                .flatten()
                .copied()
                .find(|&i| graph.nodes[i].routes.iter().any(|r| r.from.is_none()))
                .unwrap_or_default();
            graph
                .nodes
                .iter()
                .map(|node| {
                    Entry::new(rows::equipment_name(catalog, &node.equipment), Intent::None)
                })
                .collect()
        } else {
            core::mem::take(&mut self.rows)
        };
        self.tree.owned = owned;
        if !rows.is_empty() {
            self.current.index = self.current.index.min(rows.len() - 1);
            if first {
                self.tree.column = self.tree.graph.nodes[self.current.index].column;
            }
            self.tree.focus(self.current.index);
        }
        Ok(rows)
    }

    pub(super) fn bind_tree_offer(&mut self) {
        let Some(node) = self.tree.graph.nodes.get(self.current.index) else {
            return;
        };
        let entry = &mut self.rows[self.current.index];
        entry.intent = self
            .tree
            .selected(node)
            .and_then(|(route, target)| {
                (route.from.is_none() || target.is_some()).then(|| {
                    Intent::Commit(Command::Forge {
                        recipe: route.recipe.clone(),
                        target,
                    })
                })
            })
            .unwrap_or_default();
        entry.disabled = matches!(entry.intent, Intent::None);
    }

    pub(super) fn move_tree(&mut self, key: u32, step: isize) -> bool {
        let i = self.current.index;
        let tree = &mut self.tree;
        let Some(node) = tree.graph.nodes.get(i) else {
            return false;
        };
        let next = match key {
            ZL | ZR if tree.has_options() => {
                tree.choice = circle(tree.choice, step, tree.choices.len());
                tree.reveal_source(i);
                return true;
            }
            LEFT => tree
                .selected(node)
                .and_then(|(route, _)| route.from)
                .or_else(|| node.routes.iter().find_map(|r| r.from)),
            RIGHT => node.children.first().copied(),
            UP | DOWN => Some(tree.graph.vertical(i, tree.column, key == DOWN)),
            _ => None,
        };
        let Some(next) = next.filter(|&j| j != i) else {
            return false;
        };
        if matches!(key, LEFT | RIGHT) {
            tree.column = tree.graph.nodes[next].column;
        }
        self.current.index = next;
        tree.focus(next);
        tree.reveal_source(next);
        true
    }

    pub(super) fn inspected_copy(&self) -> Option<Id> {
        let i = self.current.index;
        let node = self.tree.graph.nodes.get(i)?;
        match self.tree.selected(node) {
            Some((_, target)) => target,
            None => self.tree.owned[i].first().copied(),
        }
    }

    pub(super) fn jump_tree_ready(&mut self, session: &Session, catalog: &Catalog) -> bool {
        let len = self.tree.graph.nodes.len();
        if len == 0 {
            return false;
        }
        let room = session.saved().is_some_and(Save::has_equipment_space);
        let balance = host::balance();
        let rank = host::progress();
        let can_pay = |recipe_key: &str| {
            catalog.recipes.get(recipe_key).is_some_and(|recipe| {
                (room || !matches!(recipe.product, Product::Craft { .. }))
                    && recipe.rank <= rank
                    && recipe.cost.money <= balance
                    && recipe
                        .cost
                        .materials
                        .iter()
                        .all(|(&id, &n)| host::stock(id) >= n)
            })
        };
        for offset in 1..=len {
            let idx = (self.current.index + offset) % len;
            let node = &self.tree.graph.nodes[idx];
            let ready_route = node.routes.iter().enumerate().find(|(_, route)| {
                route
                    .from
                    .is_none_or(|parent| !self.tree.owned[parent].is_empty())
                    && can_pay(&route.recipe)
            });
            if let Some((route_idx, route)) = ready_route {
                let is_direct = route.from.is_none();
                self.current.index = idx;
                self.tree.point(idx);
                if let Some(pos) = self
                    .tree
                    .choices
                    .iter()
                    .position(|&(r, target)| r == route_idx && (is_direct || target.is_some()))
                {
                    self.tree.choice = pos;
                }
                self.tree.reveal_source(idx);
                return true;
            }
        }
        false
    }

    pub(super) fn tree_question(&self, catalog: &Catalog) -> String {
        let node = &self.tree.graph.nodes[self.current.index];
        let name = rows::equipment_name(catalog, &node.equipment);
        if let Some((route, Some(id))) = self.tree.selected(node)
            && let Some(parent) = route.from.map(|i| &self.tree.graph.nodes[i])
        {
            let before = rows::equipment_name(catalog, &parent.equipment);
            return format!("派生 #{id:02}  {before} → {name}");
        }
        format!("生产  {name}")
    }
}

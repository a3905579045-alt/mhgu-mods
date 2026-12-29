//! One graph for weapon and charm recipes. A group names and orders a row.
//! Only a derive recipe creates an edge. A craft recipe never duplicates a node.
use crate::{
    Result,
    content::{Catalog, Equipment, Product},
};
use alloc::{collections::BTreeMap, format, string::String, vec, vec::Vec};

#[derive(Debug)]
pub struct Route {
    pub recipe: String,
    /// None denotes direct production, even when this node also has parents.
    pub from: Option<usize>,
}

#[derive(Debug)]
pub struct Node {
    pub equipment: String,
    pub column: usize,
    pub row: usize,
    pub routes: Vec<Route>,
    pub children: Vec<usize>,
}

#[derive(Debug, Default)]
pub struct EquipmentTree {
    pub nodes: Vec<Node>,
    pub rows: Vec<Vec<usize>>,
    pub columns: usize,
    // Most links are consecutive entries of a row. Only forks and joins
    // can pass through a visible lane with both endpoints off screen.
    cross_rows: Vec<(usize, usize)>,
}

impl EquipmentTree {
    pub fn build(catalog: &Catalog, include: impl Fn(&Equipment) -> bool) -> Result<Self> {
        let mut tree = Self::default();
        // Some filters query the game registry. Evaluate them once per definition.
        let mut ids: BTreeMap<_, _> = catalog
            .equipment
            .iter()
            .filter(|(_, def)| !def.slot.is_armor() && include(def))
            .map(|(id, _)| (id, None))
            .collect();
        for (key, recipe) in &catalog.recipes {
            let (source, dest) = match &recipe.product {
                Product::Craft { equipment } => (None, equipment),
                Product::Derive { from, into } if ids.contains_key(from) => (Some(from), into),
                _ => continue,
            };
            if !ids.contains_key(dest) {
                continue;
            }
            let mut index = |id: &String| {
                *ids.get_mut(id).unwrap().get_or_insert_with(|| {
                    let i = tree.nodes.len();
                    tree.nodes.push(Node {
                        equipment: id.clone(),
                        column: 0,
                        row: 0,
                        routes: Vec::new(),
                        children: Vec::new(),
                    });
                    i
                })
            };
            let from = source.map(&mut index);
            let to = index(dest);
            if let Some(i) = from
                && !tree.nodes[i].children.contains(&to)
            {
                tree.nodes[i].children.push(to);
            }
            tree.nodes[to].routes.push(Route {
                recipe: key.clone(),
                from,
            });
        }
        tree.layout(catalog)?;
        Ok(tree)
    }

    fn layout(&mut self, catalog: &Catalog) -> Result<()> {
        // Longest predecessor path, including a second incoming path to a
        // directly craftable node. Duplicate recipes count as a single edge.
        let mut incoming = vec![0usize; self.nodes.len()];
        let mut groups = BTreeMap::<_, Vec<usize>>::new();
        for (i, node) in self.nodes.iter().enumerate() {
            let key = &catalog.equipment[&node.equipment].group;
            let group = catalog.groups.get(key).ok_or("missing equipment group")?;
            groups.entry((group.order, key)).or_default().push(i);
            for &child in &node.children {
                incoming[child] += 1;
            }
        }
        let mut pending: Vec<_> = (0..self.nodes.len())
            .filter(|&i| incoming[i] == 0)
            .collect();
        while let Some(i) = pending.pop() {
            let next = self.nodes[i].column + 1;
            self.columns = self.columns.max(next);
            for j in 0..self.nodes[i].children.len() {
                let child = self.nodes[i].children[j];
                self.nodes[child].column = self.nodes[child].column.max(next);
                incoming[child] -= 1;
                if incoming[child] == 0 {
                    pending.push(child);
                }
            }
        }
        if incoming.iter().any(|&n| n != 0) {
            return Err("装备派生路线存在循环".into());
        }

        // A row is one chain. Splits belong in distinct groups and merges
        // are free to have other parents from different rows.
        for ((_, key), mut row) in groups {
            row.sort_by_key(|&i| self.nodes[i].column);
            for (pos, &i) in row.iter().enumerate() {
                let mut next = self.nodes[i].children.iter().filter(|&&child| {
                    &catalog.equipment[&self.nodes[child].equipment].group == key
                });
                if next.next() != row.get(pos + 1) || next.next().is_some() {
                    return Err(format!("装备分组 {key} 存在并行或断开的路线"));
                }
                self.nodes[i].row = self.rows.len();
            }
            self.rows.push(row);
        }
        // Horizontal selection follows the current group before a fork,
        // independently of recipe IDs and pack registration order.
        let rows: Vec<_> = self.nodes.iter().map(|node| node.row).collect();
        for (i, node) in self.nodes.iter_mut().enumerate() {
            let priority = |i: usize| (rows[i] != node.row, rows[i]);
            node.children.sort_by_key(|&i| priority(i));
            node.routes.sort_by_key(|route| route.from.map(priority));
            for &child in &node.children {
                if rows[child] != node.row {
                    self.cross_rows.push((i, child));
                }
            }
        }
        Ok(())
    }

    pub fn links(&self, lanes: core::ops::Range<usize>) -> impl Iterator<Item = (usize, usize)> {
        let inline = self
            .rows
            .iter()
            .skip(lanes.start)
            .take(lanes.len())
            .flat_map(|row| row.windows(2).map(|pair| (pair[0], pair[1])));
        inline.chain(self.cross_rows.iter().copied().filter(move |&(a, b)| {
            let (a, b) = (self.nodes[a].row, self.nodes[b].row);
            !lanes.is_empty() && a.min(b) < lanes.end && a.max(b) >= lanes.start
        }))
    }

    pub fn vertical(&self, current: usize, column: usize, down: bool) -> usize {
        let node = &self.nodes[current];
        let n = self.rows.len();
        let row = if down {
            (node.row + 1) % n
        } else {
            (node.row + n - 1) % n
        };
        self.rows[row]
            .iter()
            .copied()
            .min_by_key(|&i| self.nodes[i].column.abs_diff(column))
            .unwrap_or(current)
    }
}

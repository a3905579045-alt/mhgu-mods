//! The recipe graph for one weapon type. Instance and wallet choices are
//! deliberately resolved later, so each model/level occupies exactly one cell.
use crate::{
    Result,
    character::Slot,
    content::{Catalog, Equipment, Product},
};
use alloc::{collections::BTreeMap, string::String, vec::Vec};

#[derive(Debug)]
pub struct Route {
    pub recipe: String,
    /// None is an independent production recipe for this same node.
    pub from: Option<usize>,
}

#[derive(Debug)]
pub struct Node {
    pub equipment: String,
    pub level: u16,
    pub column: usize,
    pub row: usize,
    pub routes: Vec<Route>,
    pub children: Vec<usize>,
}

#[derive(Debug, Default)]
pub struct WeaponTree {
    pub nodes: Vec<Node>,
    pub rows: Vec<Vec<usize>>,
    pub columns: usize,
}

impl WeaponTree {
    /// Build only declared production and upgrade routes. A growth array by
    /// itself describes stats, not a right to purchase those levels.
    pub fn build(catalog: &Catalog, include: impl Fn(&Equipment, u16) -> bool) -> Result<Self> {
        let mut tree = Self::default();
        let mut ids = BTreeMap::new();
        let accepted = |id: &str, level| {
            catalog
                .equipment
                .get(id)
                .is_some_and(|e| e.slot == Slot::Weapon && include(e, level))
        };
        for (key, recipe) in &catalog.recipes {
            let (src, dest) = match &recipe.product {
                Product::Craft { equipment } => (None, (equipment.as_str(), 1)),
                Product::Upgrade {
                    equipment,
                    level,
                    into,
                } => {
                    if !accepted(equipment, *level) {
                        continue;
                    }
                    let target = if let Some(into) = into {
                        (into.as_str(), 1)
                    } else {
                        (
                            equipment.as_str(),
                            level.checked_add(1).ok_or("invalid level")?,
                        )
                    };
                    (Some((equipment.as_str(), *level)), target)
                }
                _ => continue,
            };
            if !accepted(dest.0, dest.1) {
                continue;
            }
            let mut index = |(equipment, level): (&str, u16)| {
                *ids.entry((String::from(equipment), level))
                    .or_insert_with(|| {
                        let i = tree.nodes.len();
                        tree.nodes.push(Node {
                            equipment: equipment.into(),
                            level,
                            column: usize::from(level - 1),
                            row: usize::MAX,
                            routes: Vec::new(),
                            children: Vec::new(),
                        });
                        i
                    })
            };
            let from = src.map(&mut index);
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
        tree.layout()?;
        Ok(tree)
    }

    fn layout(&mut self) -> Result<()> {
        // The longest predecessor path sets the column. Alternate forge
        // recipes neither create duplicate roots nor hide an incoming edge.
        let mut incoming = alloc::vec![0usize; self.nodes.len()];
        for node in &self.nodes {
            for &child in &node.children {
                incoming[child] += 1;
            }
        }
        let roots: Vec<_> = (0..self.nodes.len())
            .rev()
            .filter(|&i| incoming[i] == 0)
            .collect();
        let mut pending = roots.clone();
        while let Some(i) = pending.pop() {
            let column = self.nodes[i].column;
            self.columns = self.columns.max(column + 1);
            for j in 0..self.nodes[i].children.len() {
                let child = self.nodes[i].children[j];
                let next = &mut self.nodes[child];
                next.column = next.column.max(column + 1);
                incoming[child] -= 1;
                if incoming[child] == 0 {
                    pending.push(child);
                }
            }
        }
        if incoming.iter().any(|&n| n != 0) {
            return Err("武器派生路线存在循环".into());
        }

        // Keep each level chain horizontal. Visit the continuation first,
        // then give its deeper forks the nearest free lanes. No recursion
        // even for large user-supplied catalogs.
        let mut pending = roots;
        while let Some(i) = pending.pop() {
            if self.nodes[i].row != usize::MAX {
                continue;
            }
            let mut children = core::mem::take(&mut self.nodes[i].children);
            children.sort_by_key(|&j| self.nodes[j].equipment != self.nodes[i].equipment);
            pending.extend(children.iter().rev().copied());
            self.nodes[i].children = children;
            let previous = self.nodes[i]
                .routes
                .iter()
                .filter_map(|r| r.from)
                .find(|&j| self.nodes[j].equipment == self.nodes[i].equipment);
            let row = previous.map(|j| self.nodes[j].row).unwrap_or_else(|| {
                self.rows.push(Vec::new());
                self.rows.len() - 1
            });
            self.nodes[i].row = row;
            self.rows[row].push(i);
        }
        Ok(())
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

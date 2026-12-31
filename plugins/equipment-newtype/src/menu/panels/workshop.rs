//! Build offers from recipe keys and instance IDs. Display text is never parsed.
use super::{rows::available, *};
use crate::extensions::Extensions;
use alloc::collections::BTreeMap;
use equipment_newtype_core::{
    character::Instance,
    content::{Equipment as Definition, Recipe},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    Weapons,
    Jewels,
    Owned(Operation),
}

impl Section {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Weapons => "生产武器",
            Self::Jewels => "生产装饰品",
            Self::Owned(operation) => operation.title(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operation {
    UpgradeArmor,
    Augment,
}

impl Operation {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::UpgradeArmor => "防具强化",
            Self::Augment => "装备客制",
        }
    }

    pub(super) fn accepts(self, product: &Product, item: &Instance, piece: &Definition) -> bool {
        match (self, product) {
            (Self::UpgradeArmor, Product::UpgradeArmor { equipment, level }) => {
                piece.slot.is_armor()
                    && *equipment == item.equipment
                    && Some(*level) == item.armor_level
            }
            (
                Self::Augment,
                Product::Augment {
                    equipment,
                    group,
                    modifiers,
                },
            ) => {
                equipment.matches(&item.equipment, piece, modifiers)
                    && (!modifiers.is_empty() || item.modifiers.contains_key(group))
            }
            _ => false,
        }
    }
}

// GU equipment table kinds, in weapon selection order. Registered weapon
// types use an independent namespace even when their numeric IDs overlap.
const GU_WEAPONS: [(u16, &str); 14] = [
    (7, "大剑"),
    (14, "太刀"),
    (8, "片手剑"),
    (18, "双剑"),
    (9, "大锤"),
    (19, "狩猎笛"),
    (10, "长枪"),
    (16, "铳枪"),
    (15, "斩斧"),
    (21, "盾斧"),
    (20, "操虫棍"),
    (13, "轻弩"),
    (11, "重弩"),
    (17, "弓"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Category {
    Weapon { registered: bool, kind: u16 },
    Part(Slot),
}

impl Category {
    pub(super) fn of(piece: &Definition) -> Self {
        if piece.slot == Slot::Weapon
            && let Some(model) = piece.model
        {
            Self::Weapon {
                registered: model.registered,
                kind: model.kind,
            }
        } else {
            Self::Part(piece.slot)
        }
    }

    fn order(self) -> (u8, u16) {
        match self {
            Self::Weapon {
                registered: false,
                kind,
            } => GU_WEAPONS
                .iter()
                .position(|&(id, _)| id == kind)
                .map_or((1, kind), |i| (0, i as u16)),
            Self::Weapon {
                registered: true,
                kind,
            } => (2, kind),
            Self::Part(slot) => (3, slot as u16),
        }
    }

    pub(super) fn label(self) -> String {
        match self {
            Self::Weapon {
                registered: false,
                kind,
            } => GU_WEAPONS
                .iter()
                .find(|&&(id, _)| id == kind)
                .map_or_else(|| format!("武器 {kind}"), |&(_, name)| name.into()),
            Self::Weapon {
                registered: true,
                kind,
            } => host::registered_weapon_name(kind).unwrap_or_else(|| format!("扩展武器 {kind}")),
            Self::Part(Slot::Weapon) => "其他武器".into(),
            Self::Part(slot) => PARTS[slot as usize].into(),
        }
    }

    pub(super) fn product_title(self) -> String {
        match self {
            Self::Part(Slot::Charm) => "生产护石".into(),
            _ => format!("生产武器 · {}", self.label()),
        }
    }
}

pub(super) fn affordability(game: &Game, session: &Session) -> impl FnMut(&Recipe) -> bool {
    let room = session.saved().is_some_and(Save::has_equipment_space);
    let mut wallet = None;
    let mut stock = BTreeMap::new();
    move |recipe| {
        let (balance, rank) = *wallet.get_or_insert_with(|| (host::balance(), host::progress()));
        let cost = game.forge_cost(recipe);
        (room || !matches!(recipe.product, Product::Craft { .. }))
            && recipe.rank <= rank
            && cost.money <= balance
            && cost
                .materials
                .iter()
                .all(|(&id, &n)| *stock.entry(id).or_insert_with(|| host::stock(id)) >= n)
    }
}

fn crafts(catalog: &Catalog) -> impl Iterator<Item = (&str, &str, &Definition)> {
    catalog.recipes.iter().filter_map(|(key, recipe)| {
        let Product::Craft { equipment } = &recipe.product else {
            return None;
        };
        let piece = catalog.equipment.get(equipment)?;
        Some((key.as_str(), equipment.as_str(), piece))
    })
}

pub(super) fn owned<'a>(
    save: &'a Save,
    catalog: &'a Catalog,
) -> impl Iterator<Item = (Id, &'a Instance, &'a Definition)> {
    save.instances
        .iter()
        .filter_map(|(&id, item)| Some((id, item, catalog.definition(item).ok()?)))
}

pub(super) fn modifications<'a>(
    save: &'a Save,
    catalog: &'a Catalog,
    extensions: &'a Extensions,
    operation: Operation,
) -> impl Iterator<Item = (Category, Entry)> + 'a {
    // Copies at the same level share the offer, never the target instance.
    // Keep only levels in the box and scan the recipe table once.
    enum Upgrade<'a> {
        Missing,
        Single(&'a str),
        Multiple,
    }
    let mut upgrades = BTreeMap::new();
    let mut augments = Vec::new();
    if operation == Operation::UpgradeArmor {
        for item in save.instances.values() {
            if let Some(level) = item.armor_level {
                upgrades.insert((item.equipment.as_str(), level), Upgrade::Missing);
            }
        }
    }
    for (key, recipe) in &catalog.recipes {
        match (operation, &recipe.product) {
            (Operation::UpgradeArmor, Product::UpgradeArmor { equipment, level }) => {
                if let Some(offer) = upgrades.get_mut(&(equipment.as_str(), *level)) {
                    *offer = match offer {
                        Upgrade::Missing => Upgrade::Single(key),
                        _ => Upgrade::Multiple,
                    };
                }
            }
            (Operation::Augment, product @ Product::Augment { .. }) => augments.push(product),
            _ => {}
        }
    }
    owned(save, catalog).filter_map(move |(id, item, piece)| {
        let intent = match operation {
            Operation::UpgradeArmor => {
                if !piece.slot.is_armor() {
                    return None;
                }
                let offer = upgrades.get(&(item.equipment.as_str(), item.armor_level?))?;
                match offer {
                    Upgrade::Missing => Intent::None,
                    Upgrade::Single(key) => Intent::Commit(Command::Forge {
                        recipe: (*key).into(),
                        target: Some(id),
                    }),
                    Upgrade::Multiple => Intent::Go(Modify(id, operation)),
                }
            }
            Operation::Augment => {
                if !extensions.has_augments(piece)
                    && !augments.iter().any(|p| operation.accepts(p, item, piece))
                {
                    return None;
                }
                Intent::Go(Modify(id, operation))
            }
        };
        if !available(piece) {
            return None;
        }
        Some((
            Category::of(piece),
            Entry {
                gear: Some(id),
                current: save.outfit.equipped.get(&piece.slot) == Some(&id),
                badge: rows::armor_badge(item),
                disabled: matches!(intent, Intent::None),
                ..Entry::new(catalog.name(item), intent)
            },
        ))
    })
}

pub(super) fn categories(
    session: &Session,
    catalog: &Catalog,
    extensions: &Extensions,
    section: Section,
    shop: bool,
) -> Result<(Vec<Entry>, Vec<Vec<Entry>>)> {
    if section == Section::Jewels {
        return Ok(jewel_groups(catalog)
            .into_iter()
            .enumerate()
            .map(|(index, (name, keys))| {
                let row = Entry {
                    badge: format!("×{}", keys.len()),
                    ..Entry::go(name, MakeJewels(index))
                };
                (row, jewel_offers(catalog, keys))
            })
            .unzip());
    }
    let mut groups = BTreeMap::<Category, Vec<Entry>>::new();
    if let Section::Owned(operation) = section {
        let save = session.saved().ok_or("装备不可用")?;
        for (category, entry) in modifications(save, catalog, extensions, operation) {
            groups.entry(category).or_default().push(entry);
        }
    } else {
        for (category, entry) in products(catalog, |piece| piece.slot == Slot::Weapon) {
            groups.entry(category).or_default().push(entry);
        }
    }
    let mut categories: Vec<_> = groups.into_iter().collect();
    categories.sort_unstable_by_key(|(category, _)| category.order());
    Ok(categories
        .into_iter()
        .map(|(category, entries)| {
            let view = match section {
                Section::Owned(operation) => Workshop(category, operation),
                Section::Weapons if !shop => Tree(category),
                _ => Craft(category),
            };
            let row = Entry {
                badge: format!("×{}", entries.len()),
                ..Entry::go(category.label(), view)
            };
            (row, entries)
        })
        .unzip())
}

fn offer(label: &str, key: &str, target: Option<Id>) -> Entry {
    Entry::plan(
        label,
        Command::Forge {
            recipe: key.into(),
            target,
        },
    )
}

// The category preview and shop list follow the same group order as the tree.
pub(super) fn products(
    catalog: &Catalog,
    include: impl Fn(&Definition) -> bool,
) -> impl Iterator<Item = (Category, Entry)> {
    let mut rows: Vec<_> = crafts(catalog)
        .filter(|(_, _, piece)| include(piece) && available(piece))
        .collect();
    rows.sort_by_cached_key(|(_, _, p)| (catalog.groups[&p.group].order, &p.group));
    rows.into_iter()
        .map(|(key, _, piece)| (Category::of(piece), offer(&piece.name, key, None)))
}

#[derive(Clone, Copy)]
pub(super) struct ArmorCell {
    pub index: usize,
    pub owned: bool,
    pub equipped: bool,
}

pub(super) struct ArmorLine {
    first: usize,
    pub label: String,
    pub cells: [Option<ArmorCell>; 5],
}

#[derive(Default)]
pub(super) struct ArmorGrid {
    pub lines: Vec<ArmorLine>,
    // A sparse row must not erase the player's preferred part.
    column: usize,
}

impl ArmorGrid {
    pub fn build(&mut self, catalog: &Catalog, save: &Save, first: bool) -> Vec<Entry> {
        let held: alloc::collections::BTreeSet<_> = save
            .instances
            .values()
            .filter(|item| item.armor_level.is_some())
            .map(|item| item.equipment.as_str())
            .collect();
        let mut groups = BTreeMap::<(u32, &str), Vec<[Option<_>; 5]>>::new();
        let mut count = 0;
        for (key, equipment, piece) in crafts(catalog) {
            if !piece.slot.is_armor() || !available(piece) {
                continue;
            }
            // Group by stable ID, independent of localized names and set bonuses.
            let group = &catalog.groups[&piece.group];
            let column = piece.slot as usize - Slot::Head as usize;
            let group = groups
                .entry((group.order, &piece.group))
                .or_insert_with(|| Vec::with_capacity(1));
            // Preserve every recipe, including two offers for the same part.
            let line = group
                .iter()
                .position(|r| r[column].is_none())
                .unwrap_or(group.len());
            if line == group.len() {
                group.push([None; 5]);
            }
            group[line][column] = Some((key, equipment, piece));
            count += 1;
        }
        // Consecutive offer indices in display order let both input and paint
        // find a sparse row without a second table of cell positions.
        let mut offers = Vec::with_capacity(count);
        self.lines = Vec::with_capacity(groups.len());
        for ((_, group), lines) in groups {
            for line in lines {
                let start = offers.len();
                let cells = line.map(|entry| {
                    let (key, equipment, piece) = entry?;
                    let index = offers.len();
                    // Only the selected cell displays its price, from the recipe.
                    offers.push(Entry::plan(
                        &piece.name,
                        Command::Forge {
                            recipe: key.into(),
                            target: None,
                        },
                    ));
                    Some(ArmorCell {
                        index,
                        owned: held.contains(equipment),
                        equipped: save
                            .outfit
                            .equipped
                            .get(&piece.slot)
                            .and_then(|id| save.instances.get(id))
                            .is_some_and(|item| item.equipment == equipment),
                    })
                });
                self.lines.push(ArmorLine {
                    first: start,
                    label: catalog.groups[group].name.clone(),
                    cells,
                });
            }
        }
        if first && let Some(row) = offers.first_mut() {
            row.current = true;
            self.point(0);
        }
        offers
    }

    pub fn position(&self, index: usize) -> Option<(usize, usize)> {
        let row = self
            .lines
            .partition_point(|l| l.first <= index)
            .checked_sub(1)?;
        let col = self.lines[row]
            .cells
            .iter()
            .position(|cell| cell.is_some_and(|c| c.index == index))?;
        Some((row, col))
    }

    pub fn point(&mut self, index: usize) {
        if let Some((_, column)) = self.position(index) {
            self.column = column;
        }
    }

    pub fn navigate(&mut self, index: usize, key: u32, step: isize) -> Option<usize> {
        let (row, col) = self.position(index)?;
        let cell = if matches!(key, LEFT | RIGHT) {
            let cells = &self.lines[row].cells;
            let next = (1..cells.len())
                .map(|n| circle(col, n as isize * step, cells.len()))
                .find(|&i| cells[i].is_some())?;
            self.column = next;
            cells[next]?
        } else {
            let key = match key {
                ZL => LEFT,
                ZR => RIGHT,
                _ => key,
            };
            let next = list_step(row, key, step, self.lines.len());
            *self.lines[next]
                .cells
                .iter()
                .enumerate()
                .filter_map(|(i, cell)| Some((i, cell.as_ref()?)))
                .min_by_key(|(i, _)| i.abs_diff(self.column))?
                .1
        };
        (cell.index != index).then_some(cell.index)
    }
}

// Categories belong to the content. Keep the actual recipe key on each
// row, including when several recipes offer the same decoration.
fn jewel_groups(catalog: &Catalog) -> BTreeMap<&str, Vec<&str>> {
    let mut groups = BTreeMap::<&str, Vec<&str>>::new();
    for (key, recipe) in &catalog.recipes {
        if let Product::Decorate { jewel } = &recipe.product {
            groups
                .entry(&catalog.decorations[jewel].category)
                .or_default()
                .push(key);
        }
    }
    groups
}

pub(super) fn jewel_menu(catalog: &Catalog) -> View {
    if jewel_groups(catalog).len() > 1 {
        Categories(Section::Jewels)
    } else {
        MakeJewels(0)
    }
}

pub(super) fn jewels(catalog: &Catalog, index: usize) -> Vec<Entry> {
    let Some(keys) = jewel_groups(catalog).into_values().nth(index) else {
        return Vec::new();
    };
    jewel_offers(catalog, keys)
}

fn jewel_offers(catalog: &Catalog, keys: Vec<&str>) -> Vec<Entry> {
    let mut rows = Vec::with_capacity(keys.len());
    for key in keys {
        let recipe = &catalog.recipes[key];
        let Product::Decorate { jewel } = &recipe.product else {
            continue;
        };
        let gem = &catalog.decorations[jewel];
        let mut row = offer(jewel_name(catalog, jewel), key, None);
        row.jewel = Some(jewel.clone());
        rows.push(((gem.level, gem.stats.len()), row));
    }
    rows.sort_by_key(|(order, _)| *order);
    rows.into_iter().map(|(_, row)| row).collect()
}

pub(super) fn offers(
    session: &Session,
    catalog: &Catalog,
    id: Id,
    operation: Operation,
) -> Result<Vec<Entry>> {
    let item = session
        .saved()
        .and_then(|save| save.instances.get(&id))
        .ok_or("找不到这件装备")?;
    let piece = catalog.definition(item)?;
    if !available(piece) {
        return Err("请启用对应扩展武器插件".into());
    }
    let mut rows = Vec::new();
    let mut resets = BTreeMap::new();
    let mut options = Vec::new();
    for (key, recipe) in &catalog.recipes {
        if !operation.accepts(&recipe.product, item, piece) {
            continue;
        }
        if let Product::Augment {
            group, modifiers, ..
        } = &recipe.product
        {
            if modifiers.is_empty() {
                resets.insert(group, key);
            } else {
                options.push((group, key, recipe, modifiers));
            }
        } else {
            rows.push(offer(
                recipe.name.as_deref().unwrap_or("强化"),
                key,
                Some(id),
            ));
        }
    }
    // Keep each option in the same position after applying, replacing or
    // clearing a group. The displayed recipe and the payable one may differ.
    options.sort_by_key(|(group, key, ..)| (*group, *key));
    for (group, key, recipe, modifiers) in options {
        let current = item.modifiers.get(group) == Some(modifiers);
        let action = if current {
            resets.remove(group)
        } else {
            Some(key)
        };
        let name = recipe.name.as_deref().unwrap_or(key);
        let mut row = Entry::new(name, Intent::None);
        row.current = current;
        row.disabled = action.is_none();
        if let Some(key) = action {
            row.intent = Intent::Commit(Command::Forge {
                recipe: key.clone(),
                target: Some(id),
            });
        }
        rows.push(row);
    }
    // A content update may remove a fitted recipe but retain its reset.
    for key in resets.into_values() {
        let recipe = &catalog.recipes[key];
        let label = recipe.name.as_deref().unwrap_or(key);
        rows.push(Entry {
            current: true,
            ..Entry::plan(
                label,
                Command::Forge {
                    recipe: key.clone(),
                    target: Some(id),
                },
            )
        });
    }
    Ok(rows)
}

pub(super) fn traits(session: &mut Session, catalog: &Catalog, id: Id) -> Result<Vec<Entry>> {
    let panel = session.panel(id)?;
    Ok(crate::features::rows(catalog, &panel, None)
        .into_iter()
        .map(|row| Entry::new(row.to_string(), Intent::None))
        .collect())
}

pub(super) struct AugmentGroup {
    pub entry: Entry,
    pub options: Vec<Entry>,
}

/// Actions and recipe groups share the same indices on the parent page.
pub(super) fn augment_groups(
    session: &mut Session,
    catalog: &Catalog,
    extensions: &Extensions,
    id: Id,
    rows: &mut Vec<Entry>,
) -> Result<Vec<AugmentGroup>> {
    let panel = session.panel(id)?;
    let item = session
        .saved()
        .and_then(|save| save.instances.get(&id))
        .ok_or("找不到这件装备")?;
    let piece = catalog.definition(item)?;
    let mut groups: Vec<_> = extensions
        .augments(piece, item, &panel)
        .map(|(label, value, action)| AugmentGroup {
            entry: Entry {
                badge: value.into(),
                ..Entry::new(label, Intent::Extension(action))
            },
            options: Vec::new(),
        })
        .collect();
    if rows.is_empty() || groups.is_empty() && !piece.model.is_some_and(|m| m.registered) {
        return Ok(groups);
    }
    match recipe_groups(catalog, item, &panel, rows) {
        Some(recipes) if !groups.is_empty() || recipes.len() >= 2 => groups.extend(recipes),
        // Keep mixed or obsolete recipes together, even alongside actions.
        None if !groups.is_empty() => groups.push(AugmentGroup {
            entry: Entry::go("客制方案", Modify(id, Operation::Augment)),
            options: core::mem::take(rows),
        }),
        _ => {}
    }
    Ok(groups)
}

/// Each recipe group must control a single named enum.
fn recipe_groups(
    catalog: &Catalog,
    item: &Instance,
    panel: &Panel,
    rows: &[Entry],
) -> Option<Vec<AugmentGroup>> {
    use equipment_newtype_core::{feature::FieldKind, stat::Operation::Override};
    let mut groups = BTreeMap::new();
    for row in rows {
        let Product::Augment {
            group, modifiers, ..
        } = &catalog.recipes.get(row.recipe()?)?.product
        else {
            return None;
        };
        // The action for the fitted choice is a reset, so read its original
        // modifier from the instance rather than the empty reset recipe.
        let mods = if row.current {
            item.modifiers.get(group)?
        } else {
            modifiers
        };
        let [modifier] = mods.as_slice() else {
            return None;
        };
        let (Stat::Feature(path), [Override(index)]) =
            (&modifier.stat, modifier.operations.as_slice())
        else {
            return None;
        };
        let [key] = path.path.as_slice() else {
            return None;
        };
        let field = catalog.templates.get(&path.feature)?.fields.get(key)?;
        let FieldKind::Enum { values, .. } = &field.kind else {
            return None;
        };
        let name = field.display_value(values.get(*index as usize)?);
        let label = field.label.as_deref()?;
        let value =
            field.display_value(panel.features.get(&path.feature)?.data.get(key)?.as_str()?);
        let (source, section) = groups.entry(group).or_insert_with(|| {
            (
                path,
                AugmentGroup {
                    entry: Entry {
                        badge: value.into(),
                        ..Entry::go(label, Modify(item.id, Operation::Augment))
                    },
                    options: Vec::new(),
                },
            )
        });
        if *source != path {
            return None;
        }
        section.options.push(Entry {
            current: row.current,
            ..Entry::new(name, row.intent.clone())
        });
    }
    Some(groups.into_values().map(|(_, section)| section).collect())
}

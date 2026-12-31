//! Rows hold stable instance IDs and recipe keys. A cursor never doubles as
//! an inventory ID, a socket number or a saved loadout reference.
use super::*;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;
use equipment_newtype_core::character::Instance;
use equipment_newtype_core::content::{Equipment as Definition, Panel};
use equipment_newtype_core::stat::Stats;

fn unequip(slot: Slot, id: Id) -> Entry {
    let label = if slot == Slot::Charm {
        "卸下护石"
    } else {
        "卸下防具"
    };
    Entry::plan(label, Command::Unequip(id))
}

fn socket_summary(stats: &Stats) -> (i32, String) {
    let mut levels: Vec<u16> = stats
        .iter()
        .filter_map(|(s, &n)| match s {
            Stat::SocketLevel(_) if n > 0 => Some(n as u16),
            _ => None,
        })
        .collect();
    levels.sort_unstable_by(|a, b| b.cmp(a));
    let score = levels
        .iter()
        .take(3)
        .enumerate()
        .fold(0i32, |acc, (i, &lv)| acc + i32::from(lv) * [100, 10, 1][i]);
    let label = if levels.is_empty() {
        "—".into()
    } else {
        levels
            .iter()
            .map(|lv| lv.to_string())
            .collect::<Vec<_>>()
            .join("-")
    };
    (score, label)
}

pub(super) fn available(piece: &Definition) -> bool {
    piece.model.is_none_or(|m| {
        if piece.slot.is_armor() {
            crate::game::fits_hunter(m)
        } else {
            m.resource != u16::MAX && (!m.registered || crate::game::registered_slots(m).is_some())
        }
    })
}

pub(super) fn armor_badge(item: &Instance) -> String {
    item.armor_level
        .map(|level| format!("Lv.{level}"))
        .unwrap_or_default()
}

pub(super) fn mounted_jewel_count(save: &Save, key: &str) -> u32 {
    save.instances
        .values()
        .flat_map(|item| item.sockets.values())
        .filter(|jewel| jewel.as_str() == key)
        .count() as u32
}

pub(super) fn jewel_stats(
    catalog: &Catalog,
    jewel: &Decoration,
) -> impl ExactSizeIterator<Item = String> {
    jewel.stats.iter().map(|(stat, n)| match stat {
        Stat::Skill(id) => format!("{} +{n}", skill_name(catalog, id)),
        _ => format!("{} {n:+}", stat_name(stat)),
    })
}
pub(super) fn sockets(panel: &Panel) -> impl Iterator<Item = (u16, u16)> + '_ {
    panel.stats.iter().filter_map(|(s, &n)| match s {
        Stat::SocketLevel(id) if n > 0 => Some((*id, n as u16)),
        _ => None,
    })
}

impl Model {
    fn extension_rows<'a>(
        &'a self,
        piece: &'a Definition,
        id: Id,
    ) -> impl Iterator<Item = Entry> + 'a {
        self.game
            .extensions
            .actions(piece, id)
            .map(|(label, action)| Entry::new(label, Intent::Extension(action)))
    }

    pub(super) fn box_rows_with<'a>(
        &self,
        save: &Save,
        catalog: &Catalog,
        mut panel_of: impl FnMut(Id) -> Option<&'a Panel>,
    ) -> Vec<Entry> {
        let sort = self.active_sort(Box);
        let filter_slot = match self.box_filter {
            1..=7 => Some(SLOTS[usize::from(self.box_filter - 1)]),
            _ => None,
        };
        let mut items: Vec<(usize, bool, i32, Id, Entry)> = workshop::owned(save, catalog)
            .filter(|(_, _, piece)| filter_slot.is_none_or(|s| piece.slot == s))
            .map(|(id, item, piece)| {
                let equipped = save.outfit.equipped.get(&piece.slot) == Some(&id);
                let slot_order = piece.slot as usize;
                let stats = panel_of(id).map_or(&piece.stats, |p| &p.stats);
                let (socket_score, socket_label) = socket_summary(stats);
                let (metric, badge) = match sort {
                    1 => {
                        if piece.slot == Slot::Weapon {
                            let v = stats.get(&Stat::Attack).copied().unwrap_or_default();
                            (v, format!("攻{v}"))
                        } else if piece.slot.is_armor() {
                            let v = stats.get(&Stat::Defense).copied().unwrap_or_default();
                            (v, format!("防{v}"))
                        } else {
                            (0, "—".into())
                        }
                    }
                    2 => (socket_score, socket_label),
                    3 => {
                        let price = catalog.equipment_sell_price(&item.equipment);
                        (price as i32, format!("{price}z"))
                    }
                    _ => (0, armor_badge(item)),
                };
                let entry = Entry {
                    gear: Some(id),
                    current: equipped,
                    badge,
                    disabled: !available(piece),
                    ..Entry::new(catalog.name(item), Intent::None)
                };
                (slot_order, equipped, metric, id, entry)
            })
            .collect();
        match sort {
            1..=3 => items.sort_by(|a, b| {
                b.2.cmp(&a.2)
                    .then_with(|| a.0.cmp(&b.0))
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| a.3.cmp(&b.3))
            }),
            _ => items.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| a.3.cmp(&b.3))
            }),
        }
        items.into_iter().map(|(_, _, _, _, entry)| entry).collect()
    }

    pub(super) fn box_rows(&self, session: &mut Session, catalog: &Catalog) -> Result<Vec<Entry>> {
        let ids: Vec<Id> = session
            .saved()
            .ok_or("装备不可用")?
            .instances
            .keys()
            .copied()
            .collect();
        let mut panels: BTreeMap<Id, Arc<Panel>> = BTreeMap::new();
        for id in ids {
            if let Ok(p) = session.panel(id) {
                panels.insert(id, p);
            }
        }
        let save = session.saved().ok_or("装备不可用")?;
        Ok(self.box_rows_with(save, catalog, |id| panels.get(&id).map(Arc::as_ref)))
    }

    pub(super) fn has_equipped_jewels(&self, session: &Session) -> bool {
        session.saved().is_some_and(|save| {
            save.outfit.equipped.values().any(|id| {
                save.instances
                    .get(id)
                    .is_some_and(|item| !item.sockets.is_empty())
            })
        })
    }

    pub(super) fn armor_presets(&self, save: &Save) -> Vec<Entry> {
        let mut rows = Vec::new();
        if !self.draft.is_empty() {
            rows.push(Entry::new("保存当前搭配", Intent::NameArmor));
        }
        let current = self.matching_preset(save, &self.draft);
        for (i, preset) in save.armor_presets.iter().enumerate() {
            rows.push(Entry {
                current: current == Some(i),
                ..Entry::go(&preset.name, ArmorMenu(i))
            });
        }
        rows
    }

    pub(super) fn armor_sets(&self, save: &Save, catalog: &Catalog) -> Vec<Entry> {
        let mut groups = BTreeMap::<(u32, &str), BTreeMap<Slot, String>>::new();
        for item in save.instances.values() {
            let Some(piece) = catalog.equipment.get(&item.equipment) else {
                continue;
            };
            if !piece.slot.is_armor() || !available(piece) {
                continue;
            }
            let order = catalog
                .groups
                .get(&piece.group)
                .map_or(u32::MAX, |g| g.order);
            groups
                .entry((order, piece.group.as_str()))
                .or_default()
                .entry(piece.slot)
                .or_insert_with(|| item.equipment.clone());
        }
        let mut rows = Vec::new();
        for ((_, group_id), parts) in groups {
            if parts.len() < 2 {
                continue;
            }
            let mut looks = self.draft.clone();
            for (slot, eq) in &parts {
                looks.insert(*slot, eq.clone());
            }
            let label = catalog
                .groups
                .get(group_id)
                .map_or(group_id, |g| g.name.as_str());
            rows.push(Entry {
                badge: format!("{} 件", parts.len()),
                current: looks == self.draft,
                ..Entry::new(label, Intent::Wear(looks))
            });
        }
        rows
    }

    pub(super) fn armor_slot(&self) -> Slot {
        SLOTS[self.parent(Armor).min(4) + 1]
    }

    pub(super) fn armor_options(&self, save: &Save, catalog: &Catalog) -> Vec<Entry> {
        let mut rows = Vec::new();
        let slot = self.armor_slot();
        let mut reset = self.draft.clone();
        reset.remove(&slot);
        let mut add = |name: &str, looks: ArmorAppearances| {
            rows.push(Entry {
                current: looks == self.draft,
                ..Entry::new(name, Intent::Wear(looks))
            });
        };
        add("显示本体", reset.clone());
        let owned: BTreeSet<_> = save
            .instances
            .values()
            .map(|i| i.equipment.as_str())
            .collect();
        for key in owned {
            if let Some(piece) = catalog.equipment.get(key)
                && piece.slot == slot
                && available(piece)
            {
                let mut looks = reset.clone();
                looks.insert(slot, key.into());
                add(&piece.name, looks);
            }
        }
        rows
    }

    pub(super) fn sale_info<'a>(&'a self, session: &'a Session) -> Result<(&'a str, u32)> {
        let save = session.saved().ok_or("装备不可用")?;
        let key = if self.view() == Sale {
            self.sale_jewel.as_str()
        } else {
            self.selected()
                .and_then(|r| r.jewel.as_deref())
                .ok_or("可出售数量不足")?
        };
        save.decorations
            .get_key_value(key)
            .filter(|(_, n)| **n != 0)
            .map(|(k, &v)| (k.as_str(), v))
            .ok_or_else(|| "可出售数量不足".into())
    }
    pub(super) fn stock_rows(&self, session: &Session, catalog: &Catalog) -> Result<Vec<Entry>> {
        let save = session.saved().ok_or("装备不可用")?;
        let sort = self.active_sort(Stock);
        let filter_level = match sort {
            3 => Some(4u16),
            4 => Some(3u16),
            5 => Some(2u16),
            6 => Some(1u16),
            _ => None,
        };
        let mut items: Vec<(u16, u32, Entry)> = Vec::new();
        for (key, &n) in save.decorations.iter().filter(|(_, n)| **n > 0) {
            let level = catalog.decorations.get(key).map_or(1, |d| d.level);
            if filter_level.is_some_and(|want| level != want) {
                continue;
            }
            let mut row = Entry::new(jewel_name(catalog, key), Intent::Sell);
            row.badge = format!("×{n}");
            row.jewel = Some(key.clone());
            row.disabled = catalog
                .decorations
                .get(key)
                .is_none_or(|d| d.sell_price == 0);
            items.push((level, n, row));
        }
        match sort {
            1 => items.sort_by(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.cmp(&a.1))
                    .then_with(|| a.2.label.cmp(&b.2.label))
            }),
            2 => items.sort_by(|a, b| {
                b.1.cmp(&a.1)
                    .then_with(|| b.0.cmp(&a.0))
                    .then_with(|| a.2.label.cmp(&b.2.label))
            }),
            3..=6 => items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.label.cmp(&b.2.label))),
            _ => {}
        }
        Ok(items.into_iter().map(|(_, _, row)| row).collect())
    }
    fn replacements(&self, session: &mut Session, catalog: &Catalog) -> Result<Vec<Entry>> {
        let slot = self.slot();
        let sort = self.active_sort(Replace);
        let ids: Vec<Id> = workshop::owned(session.saved().ok_or("装备不可用")?, catalog)
            .filter(|(_, _, piece)| piece.slot == slot)
            .map(|(id, _, _)| id)
            .collect();
        let mut panels: BTreeMap<Id, Arc<Panel>> = BTreeMap::new();
        for id in ids {
            if let Ok(p) = session.panel(id) {
                panels.insert(id, p);
            }
        }
        let save = session.saved().ok_or("装备不可用")?;
        let worn_cat = (slot == Slot::Weapon)
            .then(|| {
                let id = *save.outfit.equipped.get(&Slot::Weapon)?;
                let item = save.instances.get(&id)?;
                Some(Category::of(catalog.definition(item).ok()?))
            })
            .flatten();
        let mut rows: Vec<(i32, i32, Id, Entry)> = workshop::owned(save, catalog)
            .filter(|(_, _, piece)| piece.slot == slot)
            .filter(|(_, _, piece)| {
                !(slot == Slot::Weapon
                    && sort == 1
                    && worn_cat.is_some_and(|cat| Category::of(piece) != cat))
            })
            .map(|(id, item, piece)| {
                let stats = panels.get(&id).map_or(&piece.stats, |p| &p.stats);
                let (socket_score, socket_label) = socket_summary(stats);
                let atk = stats.get(&Stat::Attack).copied().unwrap_or_default();
                let aff = stats.get(&Stat::Affinity).copied().unwrap_or_default();
                let def = stats.get(&Stat::Defense).copied().unwrap_or_default();
                let (primary, secondary, badge) = match (slot, sort) {
                    (Slot::Weapon, 2) => (atk, socket_score, format!("攻{atk}")),
                    (Slot::Weapon, 3) => (
                        aff,
                        atk,
                        if aff > 0 {
                            format!("+{aff}%")
                        } else {
                            format!("{aff}%")
                        },
                    ),
                    (Slot::Weapon, 4) => (socket_score, atk, socket_label),
                    (s, 1) if s.is_armor() => (def, socket_score, format!("防{def}")),
                    (s, 2) if s.is_armor() => (socket_score, def, socket_label),
                    (Slot::Charm, 1) => (socket_score, 0, socket_label),
                    _ => (0, 0, armor_badge(item)),
                };
                let entry = Entry {
                    gear: Some(id),
                    current: save.outfit.equipped.get(&piece.slot) == Some(&id),
                    badge,
                    disabled: !available(piece),
                    ..Entry::plan(catalog.name(item), Command::Equip(id))
                };
                (primary, secondary, id, entry)
            })
            .collect();
        match (slot, sort) {
            (Slot::Weapon, 2 | 3 | 4)
            | (Slot::Head | Slot::Chest | Slot::Arms | Slot::Waist | Slot::Legs, 1 | 2)
            | (Slot::Charm, 1) => {
                rows.sort_by(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.cmp(&a.1))
                        .then_with(|| a.2.cmp(&b.2))
                });
            }
            (Slot::Charm, 2)
            | (Slot::Head | Slot::Chest | Slot::Arms | Slot::Waist | Slot::Legs, 3) => {
                rows.sort_by(|a, b| a.3.label.cmp(&b.3.label).then_with(|| a.2.cmp(&b.2)));
            }
            _ => {}
        }
        Ok(rows.into_iter().map(|(_, _, _, entry)| entry).collect())
    }
    fn jewel_rows(&mut self, session: &mut Session, catalog: &Catalog) -> Result<Vec<Entry>> {
        let save = session.saved().ok_or("装备不可用")?;
        let mut options = Vec::new();
        if self.view() == Slots {
            let mut equipped_ids = Vec::new();
            for (part_idx, slot) in SLOTS.iter().enumerate() {
                if let Some(&id) = save.outfit.equipped.get(slot) {
                    equipped_ids.push((part_idx, id));
                }
            }
            let target_part = self.socket_part;
            let mut marked = false;
            for (part_idx, id) in equipped_ids {
                let panel = session.panel(id)?;
                let save = session.saved().ok_or("装备不可用")?;
                let gear = save.instances.get(&id).ok_or("找不到这件装备")?;
                for (key, _) in sockets(&panel) {
                    let mut row = Entry::new("", Intent::Hole(key));
                    row.gear = Some(id);
                    row.jewel = gear.sockets.get(&key).cloned();
                    if part_idx == target_part && !marked {
                        row.current = true;
                        marked = true;
                    }
                    options.push(row);
                }
            }
            if options.is_empty() {
                return Err("当前配装没有镶嵌槽".into());
            }
        } else {
            let id = self.active_gear(save).ok_or("尚未穿戴")?;
            let panel = session.panel(id)?;
            let save = session.saved().ok_or("装备不可用")?;
            let gear = save.instances.get(&id).ok_or("找不到这件装备")?;
            let socket = self.socket;
            self.socket_cap = sockets(&panel)
                .find_map(|(id, cap)| (id == socket).then_some(cap))
                .unwrap_or(1);
            let set = gear.sockets.get(&socket);
            let want_level = u16::from(self.jewel_filter);
            for (key, jewel) in &catalog.decorations {
                let current = set == Some(key);
                if !current && save.decorations.get(key).copied().unwrap_or(0) == 0 {
                    continue;
                }
                if !catalog.fits(gear, &panel, socket, key)? {
                    continue;
                }
                if want_level != 0 && jewel.level != want_level {
                    continue;
                }
                let mut row = Entry::plan(
                    jewel_name(catalog, key),
                    Command::Socket {
                        item: id,
                        socket,
                        jewel: Some(key.clone()),
                    },
                );
                row.badge = jewel_stats(catalog, jewel).collect::<Vec<_>>().join(" · ");
                row.jewel = Some(key.clone());
                row.current = current;
                options.push(row);
            }
            options.sort_by_key(|row| {
                let lv = row
                    .jewel
                    .as_ref()
                    .and_then(|k| catalog.decorations.get(k))
                    .map_or(0, |d| d.level);
                (!row.current, core::cmp::Reverse(lv))
            });
            if set.is_some() {
                options.push(Entry::plan(
                    "取下装饰品",
                    Command::Socket {
                        item: id,
                        socket,
                        jewel: None,
                    },
                ));
            }
        }
        Ok(options)
    }

    pub(super) fn category_rows(&self) -> &[Entry] {
        self.categories
            .get(self.current.index)
            .map_or(&[], Vec::as_slice)
    }

    // Lists reuse the displayed offers. A tree has its own node order, so
    // navigate by the selected recipe, including alternate craft prices.
    fn category_target(&mut self, rows: &[Entry]) -> Option<usize> {
        let parent = self.parents.last()?;
        if !matches!(parent.view, Categories(_)) || !parent.on_right {
            return None;
        }
        if matches!(self.view(), Tree(_)) {
            let rows = self.categories.get(parent.index)?;
            return self
                .tree
                .production(rows.get(parent.right_index)?.recipe()?);
        }
        (parent.right_index < rows.len()).then_some(parent.right_index)
    }

    pub(super) fn populate(
        &mut self,
        session: &mut Session,
        catalog: &Catalog,
        first: bool,
    ) -> Result<()> {
        let save = session.saved();
        let worn = save.and_then(|s| self.worn(s));
        if !matches!(self.view(), Tree(_)) {
            self.tree = tree::State::default();
        }
        if self.view() != ForgeArmor {
            self.armor_grid = workshop::ArmorGrid::default();
        }
        self.augment_title = None;
        let mut rows = Vec::new();
        match self.view() {
            Equipment => {
                rows.extend(PARTS.iter().map(|&name| Entry::new(name, Intent::None)));
                let equipped_ids: Vec<Id> = save
                    .map(|s| s.outfit.equipped.values().copied().collect())
                    .unwrap_or_default();
                self.has_sockets = equipped_ids.into_iter().any(|id| {
                    session
                        .panel(id)
                        .is_ok_and(|p| sockets(p.as_ref()).next().is_some())
                });
            }
            Box => rows = self.box_rows(session, catalog)?,
            BoxMenu => {
                let id = self.box_item.ok_or("找不到这件装备")?;
                let has_holes = session
                    .panel(id)
                    .is_ok_and(|p| sockets(p.as_ref()).next().is_some());
                let save = session.saved().ok_or("装备不可用")?;
                let item = save.instances.get(&id).ok_or("找不到这件装备")?;
                let piece = catalog.definition(item)?;
                let slot = piece.slot;
                let is_equipped = save.outfit.equipped.get(&slot) == Some(&id);
                let can_use = available(piece);
                if !is_equipped {
                    rows.push(Entry {
                        disabled: !can_use,
                        ..Entry::plan("穿戴", Command::Equip(id))
                    });
                } else {
                    if slot != Slot::Weapon {
                        rows.push(unequip(slot, id));
                    }
                    if has_holes {
                        rows.push(Entry::go("编辑装饰品", Slots));
                    }
                }
                if slot == Slot::Weapon {
                    rows.push(Entry {
                        disabled: !can_use,
                        ..Entry::go("武器外观", WeaponLook)
                    });
                }
                rows.extend(self.extension_rows(piece, id));
                if !item.sockets.is_empty() {
                    rows.push(Entry::plan("卸下装饰品", Command::ClearSockets(Some(id))));
                }
                if can_use {
                    let has_recipe = |op: Operation| {
                        catalog
                            .recipes
                            .values()
                            .any(|r| op.accepts(&r.product, item, piece))
                    };
                    if slot.is_armor() && has_recipe(Operation::UpgradeArmor) {
                        rows.push(Entry::go("防具强化", Modify(id, Operation::UpgradeArmor)));
                    }
                    if self.game.extensions.has_augments(piece) || has_recipe(Operation::Augment) {
                        rows.push(Entry::go("装备客制", Modify(id, Operation::Augment)));
                    }
                }
                let sell_price = catalog.equipment_sell_price(&item.equipment);
                rows.push(Entry {
                    disabled: is_equipped || sell_price == 0,
                    badge: if is_equipped {
                        "已装备".into()
                    } else {
                        format!("{sell_price} z")
                    },
                    ..Entry::plan("出售装备", Command::SellEquipment(id))
                });
            }
            Status => {
                let worn = &save.ok_or("装备不可用")?.outfit.equipped;
                rows.extend(SLOTS.iter().enumerate().map(|(i, slot)| Entry {
                    disabled: !worn.contains_key(slot),
                    ..Entry::new(PARTS[i], Intent::None)
                }));
            }
            Actions => {
                let label = match self.slot() {
                    Slot::Weapon => "更换武器",
                    Slot::Charm => "更换护石",
                    _ => "更换防具",
                };
                if self.slot() == Slot::Weapon && worn.is_some() {
                    rows.push(Entry::go("风格与狩技", Style));
                    rows.push(Entry::go("武器外观", WeaponLook));
                }
                rows.push(Entry::go(label, Replace));
                if let Some(id) = worn {
                    let item = save
                        .and_then(|s| s.instances.get(&id))
                        .ok_or("找不到这件装备")?;
                    if self.slot() != Slot::Weapon {
                        rows.push(unequip(self.slot(), id));
                    }
                    rows.extend(self.extension_rows(catalog.definition(item)?, id));
                    if sockets(session.panel(id)?.as_ref()).next().is_some() {
                        rows.push(Entry::go("编辑装饰品", Slots));
                    }
                }
                if self.has_equipped_jewels(session) {
                    rows.push(Entry::plan("全部卸下装饰品", Command::ClearSockets(None)));
                }
            }
            Replace => rows = self.replacements(session, catalog)?,
            Workshop(..) | Craft(_) | MakeJewels(_)
                if first
                    && let Some(parent) = self.parents.last()
                    && matches!(parent.view, Categories(_)) =>
            {
                rows = core::mem::take(&mut self.categories[parent.index]);
            }
            Workshop(category, operation) => {
                rows = workshop::modifications(
                    save.ok_or("装备不可用")?,
                    catalog,
                    &self.game.extensions,
                    operation,
                )
                .filter_map(|(kind, row)| (kind == category).then_some(row))
                .collect();
            }
            Slots | Jewels => rows = self.jewel_rows(session, catalog)?,
            WeaponLook => {
                let save = save.ok_or("尚未穿戴")?;
                let id = self.box_item.or(worn).ok_or("尚未穿戴")?;
                let gear = save.instances.get(&id).ok_or("尚未穿戴")?;
                let base = catalog.definition(gear)?;
                let mut reset = Entry::plan(
                    "显示本体",
                    Command::WeaponAppearance {
                        item: id,
                        definition: None,
                    },
                );
                reset.current = gear.weapon_appearance.is_none();
                rows.push(reset);
                let mut seen = BTreeSet::new();
                for item in save.instances.values() {
                    let Ok(piece) = catalog.definition(item) else {
                        continue;
                    };
                    if piece.can_wear_appearance(base)
                        && item.equipment != gear.equipment
                        && available(piece)
                        && seen.insert(&item.equipment)
                    {
                        let mut row = Entry::plan(
                            &piece.name,
                            Command::WeaponAppearance {
                                item: id,
                                definition: Some(item.equipment.clone()),
                            },
                        );
                        row.gear = Some(item.id);
                        row.current = gear.weapon_appearance.as_ref() == Some(&item.equipment);
                        rows.push(row);
                    }
                }
            }
            Armor => {
                rows.extend(PARTS[1..=5].iter().map(|&part| Entry::go(part, Fitting)));
                rows.push(Entry::go("整套外观", ArmorSets));
                rows.push(Entry::go("幻化组合", ArmorPresets));
            }
            Fitting => rows = self.armor_options(save.ok_or("装备不可用")?, catalog),
            ArmorSets => rows = self.armor_sets(save.ok_or("装备不可用")?, catalog),
            ArmorPresets => rows = self.armor_presets(save.ok_or("装备不可用")?),
            ArmorMenu(index) => {
                let save = save.ok_or("装备不可用")?;
                let preset = save.armor_presets.get(index).ok_or("找不到幻化组合")?;
                let usable = preset.parts.iter().all(|(slot, key)| {
                    catalog
                        .equipment
                        .get(key)
                        .is_some_and(|piece| piece.slot == *slot && available(piece))
                        && save.instances.values().any(|item| item.equipment == *key)
                });
                rows.push(Entry {
                    disabled: !usable,
                    ..Entry::plan("选用组合", Command::ArmorAppearances(preset.parts.clone()))
                });
                rows.push(Entry::new("修改名称", Intent::NameArmor));
                if !self.draft.is_empty() && self.draft != preset.parts {
                    rows.push(Entry::plan(
                        "用当前搭配覆盖",
                        Command::SaveArmorPreset {
                            index: Some(index),
                            preset: ArmorPreset {
                                name: preset.name.clone(),
                                parts: self.draft.clone(),
                            },
                        },
                    ));
                }
                rows.push(Entry::plan("删除组合", Command::DeleteArmorPreset(index)));
            }
            Stock => rows = self.stock_rows(session, catalog)?,
            Sale => {
                let (key, _) = self.sale_info(session)?;
                let mut row = Entry::plan(
                    jewel_name(catalog, key),
                    Command::SellDecoration {
                        jewel: key.into(),
                        quantity: self.quantity,
                    },
                );
                row.jewel = Some(key.into());
                rows.push(row);
            }
            Sets => {
                if let Some(save) = save {
                    for preset in &save.loadouts {
                        let mut row = Entry::new(&preset.name, Intent::None);
                        row.gear = preset.outfit.equipped.get(&Slot::Weapon).copied();
                        rows.push(row);
                    }
                }
            }
            SetMenu => {
                let index = self.parent(Sets);
                let missing = session.missing_decorations(index)?;
                rows.push(Entry {
                    disabled: !missing.is_empty(),
                    badge: if missing.is_empty() {
                        String::new()
                    } else {
                        "缺珠".into()
                    },
                    ..Entry::plan("套用组合", Command::Apply(index))
                });
                rows.push(Entry::plan(
                    "用当前配装覆盖",
                    Command::OverwritePreset { index, name: None },
                ));
                rows.push(Entry::new("修改名称", Intent::NamePreset));
                rows.push(Entry::plan("删除组合", Command::DeletePreset(index)));
                rows.push(Entry::go("登记为新组合", Record));
            }
            Record => rows.push(Entry::new(&self.name, Intent::None)),
            Forge => {
                rows.push(Entry::go(
                    Section::Weapons.title(),
                    Categories(Section::Weapons),
                ));
                rows.push(Entry::go("生产防具", ForgeArmor));
                let charms = Category::Part(Slot::Charm);
                rows.push(Entry::go(
                    "生产护石",
                    if self.origin == host::SHOP {
                        Craft(charms)
                    } else {
                        Tree(charms)
                    },
                ));
                if self.origin != host::SHOP {
                    for operation in [Operation::UpgradeArmor, Operation::Augment] {
                        rows.push(Entry::go(
                            operation.title(),
                            Categories(Section::Owned(operation)),
                        ));
                    }
                }
                rows.push(Entry::go("生产装饰品", workshop::jewel_menu(catalog)));
                if self.origin == host::SHOP {
                    rows.push(Entry::go("出售装备", Box));
                    rows.push(Entry::go("出售装饰品", Stock));
                }
            }
            Categories(section) => {
                (rows, self.categories) = workshop::categories(
                    session,
                    catalog,
                    &self.game.extensions,
                    section,
                    self.origin == host::SHOP,
                )?;
            }
            Tree(category) => {
                rows = self.tree_rows(save.ok_or("装备不可用")?, catalog, category, first)?;
            }
            ForgeArmor => {
                rows = self
                    .armor_grid
                    .build(catalog, save.ok_or("装备不可用")?, first);
            }
            Craft(category) => {
                rows = workshop::products(catalog, |piece| Category::of(piece) == category)
                    .map(|(_, entry)| entry)
                    .collect();
            }
            MakeJewels(index) => rows = workshop::jewels(catalog, index),
            Modify(id, Operation::Augment) | AugmentGroups(id) => {
                rows = workshop::offers(session, catalog, id, Operation::Augment)?;
                let groups = workshop::augment_groups(
                    session,
                    catalog,
                    &self.game.extensions,
                    id,
                    &mut rows,
                )?;
                if let Some(parent) = self.parents.last().filter(|p| p.view == AugmentGroups(id)) {
                    let group = groups
                        .into_iter()
                        .nth(parent.index)
                        .filter(|group| !group.options.is_empty())
                        .ok_or("客制分组已失效")?;
                    self.augment_title = Some(group.entry.label);
                    rows = group.options;
                } else if groups.is_empty() {
                    self.current.view = Modify(id, Operation::Augment);
                } else {
                    self.current.view = AugmentGroups(id);
                    rows = groups.into_iter().map(|group| group.entry).collect();
                }
            }
            Modify(id, operation) => rows = workshop::offers(session, catalog, id, operation)?,
            Traits(id) => rows = workshop::traits(session, catalog, id)?,
            Style => {
                self.setup = styles::Setup::read(session)?;
                rows = self.setup.overview();
            }
            view @ (PickStyle | Arts(_)) => rows = self.setup.options(view),
            Help => {}
            System => {
                for system in [Ruleset::Classic, Ruleset::Newtype] {
                    let mut row = Entry::plan(format!("{system:?}"), Command::Switch(system));
                    row.current = system == session.active();
                    rows.push(row);
                }
            }
        }
        if first
            && let Some(i) = self
                .category_target(&rows)
                .or_else(|| rows.iter().position(|row| row.current))
        {
            self.current.index = i;
        }
        self.current.index = self.current.index.min(rows.len().saturating_sub(1));
        self.rows = rows;
        if self.view() == Slots {
            self.sync_socket_part(session);
        }
        if matches!(self.view(), Categories(_)) {
            let count = self.category_rows().len();
            self.current.right_index = self.current.right_index.min(count.saturating_sub(1));
            if count == 0 {
                self.current.on_right = false;
            }
        } else {
            self.categories.clear();
        }
        if self.view() == Status && self.selected().is_some_and(|row| row.disabled) {
            self.move_part(1);
        }
        self.refresh(session, catalog);
        Ok(())
    }
}

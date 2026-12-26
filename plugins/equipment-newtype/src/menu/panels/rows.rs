//! Rows hold stable instance IDs and recipe keys. A cursor never doubles as
//! an inventory ID, a socket number or a saved loadout reference.
use super::*;
use alloc::collections::BTreeSet;
use equipment_newtype_core::character::Instance;
use equipment_newtype_core::content::{Equipment as Definition, Panel};

pub(super) fn available(piece: &Definition) -> bool {
    piece
        .model
        .is_none_or(|m| !m.registered || host::registered(m.kind, m.row, 0).is_some())
}

pub(super) fn armor_badge(item: &Instance) -> String {
    item.armor_level
        .map(|level| format!("Lv.{level}"))
        .unwrap_or_default()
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
pub(super) fn equipment_name<'a>(catalog: &'a Catalog, key: &'a str) -> &'a str {
    catalog.equipment.get(key).map_or(key, |item| &item.name)
}
pub(super) fn appearance_name<'a>(catalog: &'a Catalog, key: Option<&'a String>) -> &'a str {
    key.map_or("显示本体", |s| equipment_name(catalog, s))
}

impl Panels {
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

    pub(super) fn armor_slot(&self) -> Slot {
        SLOTS[self.parent(Armor) + 1]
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
            {
                let mut looks = reset.clone();
                looks.insert(slot, key.into());
                add(&piece.name, looks);
            }
        }
        rows
    }

    pub(super) fn sale_info<'a>(&self, session: &'a Session) -> Result<(&'a str, u32)> {
        session
            .saved()
            .and_then(|s| {
                s.decorations
                    .iter()
                    .filter(|(_, n)| **n != 0)
                    .nth(self.parent(Stock))
            })
            .map(|(k, &v)| (k.as_str(), v))
            .ok_or_else(|| "可出售数量不足".into())
    }
    pub(super) fn stock_rows(&self, session: &Session, catalog: &Catalog) -> Result<Vec<Entry>> {
        let save = session.saved().ok_or("装备不可用")?;
        let mut rows = Vec::new();
        for (key, &n) in save.decorations.iter().filter(|(_, n)| **n > 0) {
            let mut row = Entry::new(jewel_name(catalog, key), Intent::Sell);
            row.badge = format!("×{n}");
            row.jewel = Some(key.clone());
            row.disabled = catalog
                .decorations
                .get(key)
                .is_none_or(|d| d.sell_price == 0);
            rows.push(row);
        }
        Ok(rows)
    }
    pub(super) fn equipment_rows<'a>(
        &self,
        save: &'a Save,
        catalog: &'a Catalog,
        view: View,
    ) -> impl Iterator<Item = Entry> + 'a {
        let slot = self.slot();
        workshop::owned(save, catalog).filter_map(move |(id, item, piece)| {
            let intent = match view {
                Replace if piece.slot == slot => Intent::Commit(Command::Equip(id)),
                Workshop(category, operation) if Category::of(piece) == category => {
                    if !operation.includes(item, piece, catalog) {
                        return None;
                    }
                    operation.intent(id, item, piece, catalog)
                }
                _ => return None,
            };
            let disabled = !available(piece);
            if disabled && view != Replace {
                return None;
            }
            let disabled = disabled || matches!(intent, Intent::None);
            Some(Entry {
                gear: Some(id),
                current: save.outfit.equipped.get(&piece.slot) == Some(&id),
                badge: armor_badge(item),
                disabled,
                ..Entry::new(&piece.name, intent)
            })
        })
    }
    fn jewel_rows(&self, session: &mut Session, catalog: &Catalog) -> Result<Vec<Entry>> {
        let id = session
            .saved()
            .and_then(|s| self.worn(s))
            .ok_or("尚未穿戴")?;
        let panel = session.panel(id)?;
        let save = session.saved().ok_or("装备不可用")?;
        let gear = save.instances.get(&id).ok_or("找不到这件装备")?;
        let socket = self.socket;
        let mut options = Vec::new();
        if self.view() == Slots {
            for (key, _) in sockets(&panel) {
                let mut row = Entry::new("", Intent::Hole(key));
                row.jewel = gear.sockets.get(&key).cloned();
                row.current = socket == key;
                options.push(row);
            }
        } else {
            let set = gear.sockets.get(&socket);
            for (key, jewel) in &catalog.decorations {
                let current = set == Some(key);
                if !current && save.decorations.get(key).copied().unwrap_or(0) == 0 {
                    continue;
                }
                if !catalog.fits(gear, &panel, socket, key)? {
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
                row.jewel
                    .as_ref()
                    .and_then(|k| catalog.decorations.get(k))
                    .map(|d| d.level)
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

    // This list is for browsing only. The left column still owns the view
    // transition and a transaction is only built after entering that view.
    pub(super) fn refresh_category(&mut self, session: &Session, catalog: &Catalog) {
        if !matches!(self.view(), Categories(_)) {
            self.category_rows.clear();
            return;
        }
        self.category_rows = match self.selected().map(|r| &r.intent) {
            Some(Intent::Go(Craft(category) | Tree(category))) => {
                workshop::products(catalog, *category).collect()
            }
            Some(Intent::Go(MakeJewels(index))) => workshop::jewels(catalog, *index),
            Some(Intent::Go(view @ Workshop(..))) => session
                .saved()
                .map(|save| self.equipment_rows(save, catalog, *view).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        self.current.right_index = self
            .current
            .right_index
            .min(self.category_rows.len().saturating_sub(1));
        if self.category_rows.is_empty() {
            self.current.on_right = false;
        }
    }

    // Catalog order, tree order and inventory order are independent.
    fn category_target(&mut self, rows: &[Entry]) -> Option<usize> {
        let parent = self.parents.last()?;
        if !matches!(parent.view, Categories(_)) || !parent.on_right {
            return None;
        }
        let selected = self.category_rows.get(parent.right_index)?;
        if let Some(id) = selected.gear {
            return rows.iter().position(|r| r.gear == Some(id));
        }
        let recipe = selected.recipe()?;
        if matches!(self.view(), Tree(_)) {
            return self.tree.production(recipe);
        }
        rows.iter().position(|row| row.recipe() == Some(recipe))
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
        let mut rows = Vec::new();
        match self.view() {
            Equipment => rows.extend(PARTS.iter().map(|&name| Entry::new(name, Intent::None))),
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
                rows.push(Entry::go(label, Replace));
                if let Some(id) = worn {
                    if self.slot() == Slot::Weapon {
                        rows.push(Entry::go("武器外观", WeaponLook));
                        rows.push(Entry::go("风格与狩技", Style));
                    }
                    if sockets(session.panel(id)?.as_ref()).next().is_some() {
                        rows.push(Entry::go("编辑装饰品", Slots));
                    }
                }
            }
            Replace | Workshop(..) => {
                rows = self
                    .equipment_rows(save.ok_or("装备不可用")?, catalog, self.view())
                    .collect();
            }
            Slots | Jewels => rows = self.jewel_rows(session, catalog)?,
            WeaponLook => {
                let save = save.ok_or("尚未穿戴")?;
                let id = worn.ok_or("尚未穿戴")?;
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
                rows.push(Entry::go("幻化组合", ArmorPresets));
            }
            Fitting => rows = self.armor_options(save.ok_or("装备不可用")?, catalog),
            ArmorPresets => rows = self.armor_presets(save.ok_or("装备不可用")?),
            ArmorMenu(index) => {
                let save = save.ok_or("装备不可用")?;
                let preset = save.armor_presets.get(index).ok_or("找不到幻化组合")?;
                let available = preset.parts.iter().all(|(slot, key)| {
                    catalog
                        .equipment
                        .get(key)
                        .is_some_and(|piece| piece.slot == *slot)
                        && save.instances.values().any(|item| item.equipment == *key)
                });
                rows.push(Entry {
                    disabled: !available,
                    ..Entry::new("选用组合", Intent::Wear(preset.parts.clone()))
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
                if session.missing_decorations(index)?.is_empty() {
                    rows.push(Entry::plan("套用组合", Command::Apply(index)));
                }
                rows.push(Entry::go("登记当前配装", Record));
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
                    rows.push(Entry::go("出售装饰品", Stock));
                }
            }
            Categories(section) => {
                rows = workshop::categories(session, catalog, section, self.origin == host::SHOP)?
            }
            Tree(category) => {
                rows = self.tree_rows(save.ok_or("装备不可用")?, catalog, category, first)?;
            }
            ForgeArmor => {
                rows = self
                    .armor_grid
                    .build(catalog, save.ok_or("装备不可用")?, first);
            }
            Craft(category) => rows = workshop::products(catalog, category).collect(),
            MakeJewels(index) => rows = workshop::jewels(catalog, index),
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
        if self.view() == Status && self.selected().is_some_and(|row| row.disabled) {
            self.move_part(1);
        }
        self.refresh(session, catalog);
        Ok(())
    }
}

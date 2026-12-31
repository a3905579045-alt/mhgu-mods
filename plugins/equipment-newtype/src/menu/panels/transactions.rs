//! Confirm the displayed preview once. Equipping a purchase requires its own ticket.
use super::*;

impl Model {
    pub(super) fn commit(&mut self, session: &mut Session, catalog: &Catalog) -> Result<Effect> {
        let question = self.question.take();
        if question
            .as_ref()
            .is_some_and(|q| q.expected_version != Version(session.revision()))
        {
            session.cancel();
            self.preview = None;
            return Err("预览已失效".into());
        }
        let preview = self
            .preview
            .take()
            .ok_or_else(|| self.problem.clone().unwrap_or_else(|| "预览已失效".into()))?;
        // Only production creates a new instance. Upgrades keep their ID,
        // and a decoration has no equipment candidate.
        let created = preview.item().map(|(id, _)| id).filter(|id| {
            session
                .saved()
                .is_some_and(|save| !save.instances.contains_key(id))
        });
        let switching = preview.system() != session.active();
        let wearing = matches!(question.map(|q| q.command), Some(Question::Wear { .. }));
        if let Err(error) = session.confirm(&preview, &mut self.game) {
            if wearing {
                // The item was already delivered. Refresh ownership even
                // when GU refuses to activate its model.
                self.populate(session, catalog, false)?;
                return Err(format!("已入库，无法穿戴，{error}"));
            }
            self.refresh(session, catalog);
            return Err(error);
        }
        self.saved_revision = session.revision();
        if let Some(id) = created {
            // The purchase is final. Give the second dialog its own free
            // equip transaction, even if another copy can no longer be made.
            let gear = session
                .saved()
                .and_then(|s| s.instances.get(&id))
                .ok_or("找不到这件装备")?;
            let item = format!("{} #{id:02}", catalog.name(gear));
            match session.preview(Command::Equip(id), &self.game) {
                Ok(wear) => {
                    self.question = Some(
                        ConfirmModal::new(
                            "wear",
                            Question::Wear {
                                item,
                                removes_arts: removes_arts(session, &wear),
                            },
                            Version(session.revision()),
                        )
                        .with_default_choice(ConfirmChoice::Cancel),
                    );
                    self.preview = Some(wear);
                }
                Err(reason) => {
                    self.populate(session, catalog, false)?;
                    return Err(format!("已入库，无法穿戴，{reason}"));
                }
            }
            return Ok(Effect::Redraw);
        }
        if switching {
            if session.active() == Ruleset::Classic {
                return Ok(Effect::Dismiss);
            }
            self.origin = host::ROOT;
            self.root(Equipment, 0, session, catalog)?;
            return Ok(Effect::Redraw);
        }
        match self.view() {
            Replace => {
                let part = self.parent(Equipment);
                self.root(Equipment, part, session, catalog)?;
            }
            WeaponLook => {
                if self.parents.iter().any(|p| p.view == Box) {
                    self.back(session, catalog)?;
                } else {
                    let part = self.parent(Equipment);
                    self.root(Equipment, part, session, catalog)?;
                }
            }
            BoxMenu => {
                // Equipped items sort first. Keep the same copy under the
                // cursor if changing its status moved it within the grid.
                self.back(session, catalog)?;
                if let Some(id) = self.box_item
                    && let Some(index) = self.rows.iter().position(|row| row.gear == Some(id))
                {
                    self.select_row(index, session, catalog);
                }
            }
            Actions | Jewels | Sale | SetMenu | PickStyle | Arts(_) => {
                self.back(session, catalog)?
            }
            ArmorMenu(i) => {
                let applied = matches!(
                    self.selected().map(|row| &row.intent),
                    Some(Intent::Commit(Command::ArmorAppearances(_)))
                );
                self.draft_preset = match self.selected().map(|row| &row.intent) {
                    Some(Intent::Commit(Command::DeleteArmorPreset(_))) => self
                        .draft_preset
                        .filter(|&current| current != i)
                        .map(|current| if current > i { current - 1 } else { current }),
                    _ => Some(i),
                };
                if applied {
                    if let Some(save) = session.saved() {
                        self.draft.clone_from(&save.armor_appearances);
                    }
                    self.parents.pop();
                }
                self.back(session, catalog)?;
            }
            Modify(..) => {
                self.populate(session, catalog, false)?;
                if self.rows.is_empty() {
                    self.back(session, catalog)?;
                }
            }
            Record => {
                let index = session
                    .saved()
                    .map_or(0, |save| save.loadouts.len().saturating_sub(1));
                self.root(Sets, index, session, catalog)?;
            }
            _ => self.populate(session, catalog, false)?,
        }
        Ok(Effect::Redraw)
    }

    pub(super) fn confirm(&mut self, session: &mut Session, catalog: &Catalog) -> Result<Effect> {
        let Some(row) = self.selected() else {
            if self.view() == Sets {
                self.push(Record, session, catalog)?;
            }
            return Ok(Effect::Redraw);
        };
        if row.disabled {
            return Ok(Effect::Redraw);
        }
        if row.current && matches!(self.view(), PickStyle | Arts(_)) {
            self.back(session, catalog)?;
            return Ok(Effect::Redraw);
        }
        let label = if matches!(self.view(), Modify(_, Operation::Augment)) {
            let group = self.augment_title.as_deref().unwrap_or("客制");
            let action = if row.current { "撤销" } else { "" };
            format!("{action}{group}  {}", row.label)
        } else {
            row.label.clone()
        };
        let gear = row.gear;
        let jewel = row.jewel.clone();
        match row.intent.clone() {
            Intent::Go(v) => self.push(v, session, catalog)?,
            Intent::Hole(id) => {
                self.socket = id;
                self.socket_item = gear;
                self.push(Jewels, session, catalog)?;
            }
            Intent::Wear(set) => {
                if let Some(reason) = &self.problem {
                    return Err(reason.clone());
                }
                let preset = self.fitting_preset();
                let edit = session.preview(Command::ArmorAppearances(set.clone()), &self.game)?;
                session.confirm(&edit, &mut self.game)?;
                self.saved_revision = session.revision();
                self.draft_preset = preset;
                self.draft = set;
                if matches!(self.view(), ArmorMenu(_)) {
                    self.parents.pop();
                }
                self.back(session, catalog)?;
            }
            Intent::NameArmor => {
                let presets = &session.saved().ok_or("装备不可用")?.armor_presets;
                let name = if let ArmorMenu(i) = self.view() {
                    presets.get(i).ok_or("找不到幻化组合")?.name.clone()
                } else {
                    let mut n = presets.len() + 1;
                    loop {
                        let name = format!("我的幻化 {n:02}");
                        if !presets.iter().any(|p| p.name == name) {
                            break name;
                        }
                        n += 1;
                    }
                };
                return Ok(Effect::preset_name(name));
            }
            Intent::Extension(action) => {
                if self.saved_revision != session.revision() || !session.place().may_edit() {
                    return Err("预览已过期".into());
                }
                let item = session
                    .saved()
                    .and_then(|s| s.instances.get(&action.item))
                    .ok_or("找不到这件装备")?;
                let page = self.game.extensions.open(catalog, item, action)?;
                return Ok(Effect::Dialog(page));
            }
            Intent::NamePreset => {
                let index = self.parent(Sets);
                let presets = &session.saved().ok_or("装备不可用")?.loadouts;
                return Ok(Effect::preset_name(
                    presets.get(index).ok_or("找不到装备组合")?.name.clone(),
                ));
            }
            Intent::Sell => {
                self.sale_jewel = jewel.unwrap_or_default();
                self.quantity = 1;
                self.push(Sale, session, catalog)?;
            }
            Intent::None => match self.view() {
                Equipment if self.slot() == Slot::Weapon => self.push(Replace, session, catalog)?,
                Equipment => self.push(Actions, session, catalog)?,
                Box => {
                    self.box_item = gear;
                    self.push(BoxMenu, session, catalog)?;
                }
                Sets => self.push(SetMenu, session, catalog)?,
                Record => return self.commit(session, catalog),
                _ => {}
            },
            Intent::Commit(cmd) => {
                if matches!(cmd,Command::Switch(s) if s==session.active()) {
                    if self.origin == host::OPEN {
                        return Ok(Effect::Dismiss);
                    }
                    self.root(Equipment, 0, session, catalog)?;
                    return Ok(Effect::Redraw);
                }
                // GU stock can change while the cursor stays on this offer.
                // A retry must build a fresh preview before asking for payment.
                if self.problem.is_some() {
                    self.refresh(session, catalog);
                }
                if let Some(reason) = &self.problem {
                    return Err(reason.clone());
                }
                let preview = self.preview.as_ref().ok_or("无法预览")?;
                let removes = removes_arts(session, preview);
                if matches!(
                    cmd,
                    Command::Forge { .. }
                        | Command::Switch(_)
                        | Command::Apply(_)
                        | Command::ArmorAppearances(_)
                        | Command::SaveArmorPreset { .. }
                        | Command::DeleteArmorPreset(_)
                        | Command::OverwritePreset { .. }
                        | Command::DeletePreset(_)
                        | Command::ClearSockets(_)
                        | Command::SellEquipment(_)
                ) || removes
                {
                    let prompt = if preview.is_first_switch() {
                        "领取初始装备并切换至 Newtype".into()
                    } else if let Command::Apply(index) = cmd {
                        let name = &session.saved().ok_or("装备不可用")?.loadouts[index].name;
                        if removes {
                            format!("套用装备组合「{name}」？\n将卸下不兼容的狩技")
                        } else {
                            format!("套用装备组合「{name}」？\n将按组合更换当前装备与装饰品")
                        }
                    } else if removes {
                        "将卸下不兼容的狩技".into()
                    } else if let Command::SellEquipment(id) = cmd {
                        let name = session
                            .saved()
                            .and_then(|s| s.instances.get(&id))
                            .map_or("装备", |it| catalog.name(it));
                        format!("出售  {name} #{id:02}")
                    } else if let Command::ClearSockets(Some(_)) = cmd {
                        "卸下此装备上的全部装饰品？".into()
                    } else if let Command::ClearSockets(None) = cmd {
                        "卸下全部已装备的装饰品？".into()
                    } else if let Command::OverwritePreset { index, .. } = cmd {
                        let name = &session.saved().ok_or("装备不可用")?.loadouts[index].name;
                        format!("用当前配装覆盖「{name}」？")
                    } else if let Command::DeletePreset(index) = cmd {
                        let name = &session.saved().ok_or("装备不可用")?.loadouts[index].name;
                        format!("删除装备组合「{name}」？")
                    } else if let ArmorMenu(i) = self.view() {
                        let name = &session.saved().ok_or("装备不可用")?.armor_presets[i].name;
                        if matches!(cmd, Command::ArmorAppearances(_)) {
                            format!("选用幻化组合「{name}」？\n将按组合替换当前防具外观")
                        } else if matches!(cmd, Command::DeleteArmorPreset(_)) {
                            format!("删除「{name}」？")
                        } else {
                            format!("用当前搭配覆盖「{name}」？")
                        }
                    } else if matches!(self.view(), Tree(_)) {
                        self.tree_question(session, catalog)
                    } else if let Command::Forge {
                        target: Some(id), ..
                    } = cmd
                        && matches!(
                            self.view(),
                            Workshop(_, Operation::UpgradeArmor)
                                | Modify(_, Operation::UpgradeArmor)
                        )
                    {
                        let item = session
                            .saved()
                            .and_then(|s| s.instances.get(&id))
                            .ok_or("找不到这件装备")?;
                        let name = catalog.name(item);
                        let level = item.armor_level.ok_or("只有防具可以强化")?;
                        format!("强化  {name} #{id:02}  Lv.{level} → {}", level + 1)
                    } else if let Command::Switch(s) = cmd {
                        format!("恢复 {s:?} 的穿戴、镶嵌与外观")
                    } else {
                        label
                    };
                    self.question = Some(ConfirmModal::new(
                        "transaction",
                        Question::Confirm(prompt),
                        Version(session.revision()),
                    ));
                } else {
                    return self.commit(session, catalog);
                }
            }
        }
        Ok(Effect::Redraw)
    }
}

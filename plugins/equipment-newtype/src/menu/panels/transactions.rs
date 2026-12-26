//! Confirm the displayed preview once. Equipping a purchase requires its own ticket.
use super::*;

impl Panels {
    pub(super) fn commit(&mut self, session: &mut Session, catalog: &Catalog) -> Result<u32> {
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
        if let Err(error) = session.confirm(&preview, &mut Game) {
            if wearing {
                // The item was already delivered. Refresh ownership even
                // when GU refuses to activate its model.
                self.populate(session, catalog, false)?;
                return Err(format!("已入库，无法穿戴：{}", error_text(&error)));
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
            let item = format!(
                "{} #{id:02}",
                rows::equipment_name(catalog, &gear.equipment)
            );
            match session.preview(Command::Equip(id), &Game) {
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
                    return Err(format!("已入库，无法穿戴：{}", error_text(&reason)));
                }
            }
            return Ok(host::OVERLAY);
        }
        if switching {
            if session.active() == Ruleset::Classic {
                return Ok(host::DISMISS);
            }
            self.origin = host::ROOT;
            self.root(Equipment, 0, session, catalog)?;
            return Ok(host::OVERLAY);
        }
        match self.view() {
            Replace | WeaponLook => {
                let part = self.parent(Equipment);
                self.root(Equipment, part, session, catalog)?;
            }
            Jewels | Sale | SetMenu | PickStyle | Arts(_) => self.back(session, catalog)?,
            ArmorMenu(i) => {
                self.draft_preset = match self.selected().map(|row| &row.intent) {
                    Some(Intent::Commit(Command::DeleteArmorPreset(_))) => self
                        .draft_preset
                        .filter(|&current| current != i)
                        .map(|current| if current > i { current - 1 } else { current }),
                    _ => Some(i),
                };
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
        Ok(host::OVERLAY)
    }

    pub(super) fn confirm(&mut self, session: &mut Session, catalog: &Catalog) -> Result<u32> {
        let Some(row) = self.selected() else {
            if self.view() == Sets {
                self.push(Record, session, catalog)?;
            }
            return Ok(host::OVERLAY);
        };
        if row.disabled {
            return Ok(host::OVERLAY);
        }
        if row.current && matches!(self.view(), PickStyle | Arts(_)) {
            self.back(session, catalog)?;
            return Ok(host::OVERLAY);
        }
        let label = if matches!(self.view(), Modify(_, Operation::Augment)) {
            format!(
                "{}  {}",
                if row.current {
                    "撤销客制"
                } else {
                    "客制"
                },
                row.label
            )
        } else {
            row.label.clone()
        };
        match row.intent.clone() {
            Intent::Go(v) => self.push(v, session, catalog)?,
            Intent::Hole(id) => {
                self.socket = id;
                self.push(Jewels, session, catalog)?;
            }
            Intent::Wear(set) => {
                if let Some(reason) = &self.problem {
                    return Err(reason.clone());
                }
                self.draft_preset = self.fitting_preset();
                self.draft = set;
                if matches!(self.view(), ArmorMenu(_)) {
                    self.parents.pop();
                }
                self.back(session, catalog)?;
            }
            Intent::NameArmor => {
                let presets = &session.saved().ok_or("装备不可用")?.armor_presets;
                self.name = if let ArmorMenu(i) = self.view() {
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
                self.rename = true;
            }
            Intent::Sell => {
                self.quantity = 1;
                self.push(Sale, session, catalog)?;
            }
            Intent::None => match self.view() {
                Equipment => self.push(Actions, session, catalog)?,
                Sets => self.push(SetMenu, session, catalog)?,
                Record => return self.commit(session, catalog),
                _ => {}
            },
            Intent::Commit(cmd) => {
                if matches!(cmd,Command::Switch(s) if s==session.active()) {
                    if self.origin == host::OPEN {
                        return Ok(host::DISMISS);
                    }
                    self.root(Equipment, 0, session, catalog)?;
                    return Ok(host::OVERLAY);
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
                        | Command::SaveArmorPreset { .. }
                        | Command::DeleteArmorPreset(_)
                ) || removes
                {
                    let prompt = if preview.is_first_switch() {
                        "领取初始装备并切换至 Newtype".into()
                    } else if removes {
                        "将卸下不兼容的狩技".into()
                    } else if let ArmorMenu(i) = self.view() {
                        let name = &session.saved().ok_or("装备不可用")?.armor_presets[i].name;
                        if matches!(cmd, Command::DeleteArmorPreset(_)) {
                            format!("删除「{name}」？")
                        } else {
                            format!("用当前搭配覆盖「{name}」？")
                        }
                    } else if matches!(self.view(), Tree(_)) {
                        self.tree_question(catalog)
                    } else if let Command::Forge {
                        target: Some(id), ..
                    } = cmd
                        && matches!(
                            self.view(),
                            Workshop(_, Operation::Upgrade) | Modify(_, Operation::Upgrade)
                        )
                    {
                        let item = session
                            .saved()
                            .and_then(|s| s.instances.get(&id))
                            .ok_or("找不到这件装备")?;
                        let name = rows::equipment_name(catalog, &item.equipment);
                        format!(
                            "强化  {name} #{id:02}  Lv.{} → {}",
                            item.level,
                            item.level + 1
                        )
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
        Ok(host::OVERLAY)
    }
}

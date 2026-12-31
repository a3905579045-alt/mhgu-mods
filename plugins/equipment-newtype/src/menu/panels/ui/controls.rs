use super::*;

impl Model {
    pub(super) fn footer(&self, c: &mut Canvas, session: &Session) {
        let mut hints: Vec<(u32, &str)> = Vec::new();
        let mut focus_key = None;
        if self.notice.is_some() {
            hints.push((B, "返回"));
        } else if self.question.is_some() {
            hints.extend([(A, "确认"), (B, "取消")]);
        } else if self.stats {
            if self.stats_pages(session) > 1 {
                let next = self
                    .ranged_title(session)
                    .filter(|_| !self.status_overview());
                let hint = match (next, self.stats_page) {
                    (Some(name), 0) => name,
                    (Some(_), _) => "能力值",
                    _ => "翻页",
                };
                hints.push((PAGE_KEYS, hint));
            }
            hints.extend([(X, "关闭"), (B, "返回")]);
        } else if self.limited && self.origin != host::STATUS {
            hints.push((B, "返回"));
        } else if self.view() == Help {
            hints.extend([(Y, "关闭"), (B, "返回")]);
        } else {
            if let Some((left, right, second)) = self.pane_labels() {
                hints.extend([(ZL, left), (ZR, right)]);
                focus_key = Some(if second { ZR } else { ZL });
            }
            if self.current.on_right && matches!(self.view(), Categories(_)) {
                hints.push((A, "查看"));
                if self.category_rows().len() > PAGE {
                    hints.push((PAGE_KEYS, "翻页"));
                }
                hints.push((B, "返回"));
            } else if self.current.on_right {
                if self.can_show_sources() {
                    hints.push((
                        A,
                        if self.current.sources {
                            "收起来源"
                        } else {
                            "技能来源"
                        },
                    ));
                }
                if self.stats_allowed(session) {
                    hints.push((
                        X,
                        if self.status_overview() {
                            self.ranged_title(session).unwrap_or("武器专页")
                        } else {
                            "能力值"
                        },
                    ));
                }
                if matches!(self.view(), Replace | Stock) && self.sort_modes().len() > 1 {
                    hints.push((Y, "排序筛选"));
                }
                hints.push((B, "返回"));
            } else {
                self.primary_keys(session, &mut hints);
            }
        }
        let mut x = 26;
        for (key, hint) in hints {
            let current = focus_key == Some(key);
            draw_key(c, x, 677, key, current);
            let w = hint.chars().count() as i32 * 18;
            key_target(c, Rect(x - 4, 663, w + 48, 55), key);
            c.label(
                Rect(x + 38, 673, w, 34),
                17,
                if current { LIME } else { WHITE },
                Left,
                hint,
            );
            x += w + 54;
        }
    }

    fn primary_keys(&self, session: &Session, hints: &mut Vec<(u32, &'static str)>) {
        let a = match self.view() {
            Equipment if self.slot() == Slot::Weapon => "更换装备",
            Equipment | Box => "操作",
            BoxMenu => "选择",
            Modify(_, Operation::Augment) if self.selected().is_some_and(|r| r.current) => "撤销",
            Modify(_, Operation::Augment) => "客制",
            Workshop(_, Operation::UpgradeArmor)
                if self.selected().and_then(Entry::recipe).is_some() =>
            {
                "强化"
            }
            Actions | SetMenu | System | Forge | Categories(_) | Workshop(..)
            | AugmentGroups(_) => "选择",
            Slots => "镶嵌",
            Replace => "穿戴",
            WeaponLook => "应用",
            Jewels => {
                if self.selected().is_some_and(|r| r.jewel.is_none()) {
                    "取下"
                } else {
                    "镶嵌"
                }
            }
            Status => "",
            Armor if self.parent(Armor) == 5 => "整套外观",
            Armor if self.parent(Armor) == 6 => "查看组合",
            Armor => "选择外观",
            Fitting | ArmorSets => "应用",
            ArmorPresets
                if self
                    .selected()
                    .is_some_and(|r| matches!(r.intent, Intent::NameArmor)) =>
            {
                "命名保存"
            }
            ArmorPresets => "操作",
            ArmorMenu(_) => "选择",
            Stock => "出售",
            Sale => "确认出售",
            Sets if self.rows.is_empty() => "登记当前配装",
            Sets => "操作",
            Record => "登记",
            ForgeArmor if self.problem.is_some() => "",
            ForgeArmor => "生产",
            Tree(_) => self
                .tree
                .graph
                .nodes
                .get(self.current.index)
                .map_or("", |node| self.tree.action(node)),
            Style => "更换",
            PickStyle | Arts(_) if self.selected().is_some_and(|r| r.current) => "",
            PickStyle => "应用",
            Arts(_) => "装备",
            Traits(_) => "",
            _ if self
                .selected()
                .is_some_and(|row| matches!(row.intent, Intent::None)) =>
            {
                ""
            }
            _ => "确认",
        };
        if self.view() == Box {
            hints.extend([(ZL, "上一类"), (ZR, "下一类")]);
        }
        if !a.is_empty()
            && !self.selected().is_some_and(|r| r.disabled)
            && (!self.rows.is_empty() || self.view() == Sets)
        {
            hints.push((A, a));
        }
        if self.view() == Equipment {
            if self.has_sockets {
                hints.push((Y, "装饰品"));
            }
            if self.slot() == Slot::Weapon
                && let Some(name) = self.ranged_title(session)
            {
                hints.push((LEFT, name));
            }
            hints.push((
                RIGHT,
                if self.slot() == Slot::Weapon {
                    "武器操作"
                } else {
                    "更换"
                },
            ));
        }
        if self.stats_allowed(session) {
            hints.push((X, "能力值"));
        }
        if self.augmented_weapon().is_some() {
            hints.push((Y, "武器特性"));
        }
        if self.rows.len() > PAGE
            && matches!(
                self.view(),
                Categories(Section::Jewels | Section::Owned(_))
                    | BoxMenu
                    | Actions
                    | AugmentGroups(_)
                    | Modify(..)
                    | Traits(_)
                    | Craft(_)
                    | Workshop(..)
                    | MakeJewels(_)
                    | Fitting
                    | ArmorSets
                    | ArmorPresets
                    | PickStyle
                    | Arts(_)
                    | Replace
            )
        {
            hints.push((PAGE_KEYS, "翻页"));
        }
        match self.view() {
            Slots => {
                if self.selected().is_some_and(|r| r.jewel.is_some()) {
                    hints.push((Y, "取下"));
                } else if self.has_equipped_jewels(session) {
                    hints.push((Y, "全部卸下"));
                }
            }
            Box => {
                hints.push((Y, "排序"));
            }
            Replace | Stock if self.sort_modes().len() > 1 => {
                hints.push((Y, "排序筛选"));
            }
            ForgeArmor => {
                hints.push((
                    Y,
                    if self.armor_set_tryon {
                        "单件试穿"
                    } else {
                        "整套试穿"
                    },
                ));
            }
            Tree(_) => {
                hints.push((Y, "跳至可制"));
            }
            Style => {
                if let Some(i) = self.art_slot() {
                    if let Some(action) = self.setup.sp_action(i) {
                        hints.push((X, action));
                    }
                    hints.push((Y, "卸下"));
                }
            }
            System => hints.push((Y, "操作说明")),
            Sets if !self.rows.is_empty() => hints.push((Y, "登记配装")),
            Record => hints.push((Y, "改名")),
            WeaponLook => hints.push((X, "显示本体")),
            Armor => {
                if self.current.index < 5 && self.draft.contains_key(&SLOTS[self.current.index + 1])
                {
                    hints.push((Y, "还原此部位"));
                }
                if !self.draft.is_empty() {
                    hints.push((X, "全部还原"));
                }
            }
            Sale => {
                if let Ok((_, n)) = self.sale_info(session)
                    && n > 1
                {
                    hints.push((
                        X,
                        if self.quantity == n {
                            "最少"
                        } else {
                            "最多"
                        },
                    ));
                }
            }
            Jewels if self.rows.iter().any(|r| r.jewel.is_none()) => hints.push((Y, "快速取下")),
            Jewels if self.jewel_filter != 0 || self.socket_cap > 1 => {
                hints.push((Y, "筛选孔级"));
            }
            _ => {}
        }
        hints.push((
            B,
            if self.parents.is_empty()
                || matches!(
                    self.view(),
                    Categories(_)
                        | Craft(_)
                        | ForgeArmor
                        | Tree(_)
                        | Workshop(..)
                        | AugmentGroups(_)
                        | MakeJewels(_)
                        | Modify(..)
                        | Traits(_)
                        | Style
                        | Slots
                )
            {
                "返回"
            } else {
                "取消"
            },
        ));
    }
}

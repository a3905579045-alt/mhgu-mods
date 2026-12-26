use super::*;

impl Panels {
    pub(super) fn footer(&self, c: &mut Canvas, session: &Session) {
        let mut hints: Vec<(&str, &str)> = Vec::new();
        let mut focus_key = None;
        if self.notice.is_some() {
            hints.push(("B", "返回"));
        } else if self.question.is_some() {
            hints.extend([("A", "确认"), ("B", "取消")]);
        } else if self.stats {
            if self.stats_pages(session) > 1 {
                hints.push(("←→", "翻页"));
            }
            hints.extend([("X", "关闭"), ("B", "返回")]);
        } else if self.limited && self.origin != host::STATUS {
            hints.push(("B", "返回"));
        } else if self.view() == Help {
            hints.extend([("Y", "关闭"), ("B", "返回")]);
        } else {
            if let Some((left, right, second)) = self.pane_labels() {
                hints.extend([("ZL", left), ("ZR", right)]);
                focus_key = Some(if second { "ZR" } else { "ZL" });
            }
            if self.current.on_right && matches!(self.view(), Categories(_)) {
                hints.push(("A", "查看"));
                if self.category_rows.len() > PAGE {
                    hints.push(("←→", "翻页"));
                }
                hints.push(("B", "返回"));
            } else if self.current.on_right {
                if self.can_show_sources() {
                    hints.push((
                        "A",
                        if self.current.sources {
                            "收起来源"
                        } else {
                            "技能来源"
                        },
                    ));
                }
                if self.stats_allowed(session) {
                    hints.push(("X", "能力值"));
                }
                hints.push(("B", "返回"));
            } else {
                self.primary_keys(session, &mut hints);
            }
        }
        let mut x = 26;
        for (key, hint) in hints {
            let current = focus_key == Some(key);
            if current {
                let r = Rect(x, 677, 32, 27);
                c.fill(r, 0xff42401c);
                c.border(r, LIME, 1.4);
                c.label(r, 17, LIME, Center, key);
            } else {
                keycap(c, x, 677, key, true);
            }
            let w = hint.chars().count() as i32 * 19;
            key_target(c, Rect(x - 4, 663, w + 54, 55), key);
            c.label(
                Rect(x + 40, 673, w, 34),
                18,
                if current { LIME } else { WHITE },
                Left,
                hint,
            );
            x += w + 66;
        }
    }

    fn primary_keys(&self, session: &Session, hints: &mut Vec<(&'static str, &'static str)>) {
        let a = match self.view() {
            Equipment => "操作",
            Modify(_, Operation::Augment) if self.selected().is_some_and(|r| r.current) => "撤销",
            Modify(_, Operation::Augment) => "客制",
            Workshop(_, Operation::UpgradeArmor)
                if self.selected().and_then(Entry::recipe).is_some() =>
            {
                "强化"
            }
            Actions | SetMenu | System | Forge | Categories(_) | Workshop(..) => "选择",
            Slots => "选择装饰品",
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
            Armor if self.parent(Armor) == 5 => "查看组合",
            Armor => "选择外观",
            Fitting => "选定",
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
        if !a.is_empty()
            && !self.selected().is_some_and(|r| r.disabled)
            && (!self.rows.is_empty() || self.view() == Sets)
        {
            hints.push(("A", a));
        }
        if self.stats_allowed(session) {
            hints.push(("X", "能力值"));
        }
        if self.tuning_weapon().is_some() {
            hints.push(("Y", "武器特性"));
        }
        if self.rows.len() > PAGE
            && matches!(
                self.view(),
                Categories(_)
                    | Modify(..)
                    | Traits(_)
                    | Craft(_)
                    | Workshop(..)
                    | MakeJewels
                    | Fitting
                    | ArmorPresets
                    | PickStyle
                    | Arts(_)
            )
        {
            hints.push(("←→", "翻页"));
        }
        match self.view() {
            Style => {
                if let Some(i) = self.art_slot() {
                    if let Some(action) = self.setup.sp_action(i) {
                        hints.push(("X", action));
                    }
                    hints.push(("Y", "卸下"));
                }
            }
            System => hints.push(("Y", "操作说明")),
            Sets if !self.rows.is_empty() => hints.push(("Y", "登记当前配装")),
            Record => hints.push(("Y", "改名")),
            WeaponLook => hints.push(("X", "显示本体")),
            Armor => {
                if !self.draft.is_empty() {
                    hints.push(("X", "全部还原"));
                }
                if session
                    .saved()
                    .is_some_and(|s| s.armor_appearances != self.draft)
                {
                    hints.push(("Y", "应用幻化"));
                }
            }
            Sale => {
                if let Ok((_, n)) = self.sale_info(session)
                    && n > 1
                {
                    hints.push((
                        "X",
                        if self.quantity == n {
                            "最少"
                        } else {
                            "最多"
                        },
                    ));
                }
            }
            Jewels if self.rows.iter().any(|r| r.jewel.is_none()) => {
                hints.push(("Y", "取下装饰品"))
            }
            _ => {}
        }
        hints.push((
            "B",
            if self.parents.is_empty()
                || matches!(
                    self.view(),
                    Categories(_)
                        | Craft(_)
                        | ForgeArmor
                        | Tree(_)
                        | Workshop(..)
                        | MakeJewels
                        | Modify(..)
                        | Traits(_)
                        | Style
                )
            {
                "返回"
            } else {
                "取消"
            },
        ));
    }
}

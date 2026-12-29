//! Primary and secondary cursors share the existing preview. Changing the
//! skill focus must never rebuild or confirm a pending equipment transaction.
use super::*;

pub(super) fn grid_step(index: usize, key: u32, cols: usize, len: usize) -> usize {
    if len == 0 || cols == 0 {
        return 0;
    }
    match key {
        LEFT => {
            if index > 0 {
                index - 1
            } else {
                len - 1
            }
        }
        RIGHT => {
            if index + 1 < len {
                index + 1
            } else {
                0
            }
        }
        UP => {
            if index >= cols {
                index - cols
            } else {
                let col = index % cols;
                let last_row = (len - 1) / cols;
                (last_row * cols + col).min(len - 1)
            }
        }
        DOWN => {
            if index + cols < len {
                index + cols
            } else {
                (index % cols).min(len - 1)
            }
        }
        _ => index,
    }
}

pub(super) fn list_step(index: usize, key: u32, step: isize, len: usize) -> usize {
    if !matches!(key, LEFT | RIGHT) {
        circle(index, step, len)
    } else if len > PAGE {
        (circle(index / PAGE, step, len.div_ceil(PAGE)) * PAGE + index % PAGE).min(len - 1)
    } else {
        index
    }
}

impl Panels {
    pub(super) fn switch_tab(
        &mut self,
        next: usize,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<()> {
        self.root(TABS[next].0, 0, session, catalog)
    }

    pub(super) fn pane_labels(&self) -> Option<(&'static str, &'static str, bool)> {
        match self.view() {
            Armor | Fitting | ArmorSets | ArmorPresets | PickStyle | Arts(_) | Status => {
                self.panes()
            }
            Style if !self.rows.is_empty() => self.panes(),
            Categories(_) if !self.category_rows().is_empty() => self.panes(),
            _ if !self.skill_rows.is_empty() => self.panes(),
            _ => None,
        }
    }

    pub(super) fn panes(&self) -> Option<(&'static str, &'static str, bool)> {
        let labels = match self.view() {
            Armor | Fitting | ArmorSets | ArmorPresets => {
                let right = match self.parent(Armor) {
                    5 => "整套",
                    6 => "组合",
                    _ => "外观",
                };
                return Some(("部位", right, self.view() != Armor));
            }
            Style | PickStyle | Arts(_) => {
                return Some(("配置", "候选", self.view() != Style));
            }
            Categories(Section::Jewels) => ("分类", "装饰品"),
            Categories(_) => ("分类", "装备"),
            Status | Equipment => ("装备", "技能"),
            Replace => ("候选", "技能"),
            Slots => ("孔位", "技能"),
            Jewels => ("装饰品", "技能"),
            Sets => ("组合", "技能"),
            Record => ("登记", "技能"),
            Stock => ("装饰品", "技能等级"),
            System => ("系统", "技能"),
            _ => return None,
        };
        Some((labels.0, labels.1, self.current.on_right))
    }

    pub(super) fn focus_side(
        &mut self,
        right: bool,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<()> {
        match self.view() {
            Armor | Style => {
                if right && let Some(Intent::Go(next)) = self.selected().map(|row| &row.intent) {
                    self.push(*next, session, catalog)?;
                }
            }
            Fitting | ArmorSets | ArmorPresets | PickStyle | Arts(_) => {
                if !right {
                    let candidate = self.current.index;
                    self.back(session, catalog)?;
                    self.current.candidate = Some(candidate);
                }
            }
            _ => self.current.on_right = right,
        }
        Ok(())
    }

    pub(super) fn can_show_sources(&self) -> bool {
        self.skill_rows
            .get(self.current.right_index)
            .is_some_and(|row| !row.source.is_empty())
    }

    pub(super) fn inspect_skill(&mut self, key: u32, step: isize) {
        match key {
            LEFT | RIGHT if self.view() == Stock => {
                self.current.right_index =
                    circle(self.current.right_index, step, self.skill_rows.len())
            }
            UP | DOWN => {
                self.current.right_index =
                    circle(self.current.right_index, step, self.skill_rows.len())
            }
            A if self.can_show_sources() => self.current.sources = !self.current.sources,
            _ => {}
        }
    }

    pub(super) fn move_part(&mut self, step: isize) {
        for _ in 0..self.rows.len() {
            self.current.index = circle(self.current.index, step, self.rows.len());
            if !self.rows[self.current.index].disabled {
                break;
            }
        }
    }

    pub(super) fn select_row(&mut self, index: usize, session: &mut Session, catalog: &Catalog) {
        if index == self.current.index || index >= self.rows.len() {
            return;
        }
        match self.view() {
            Status if self.rows[index].disabled => return,
            Tree(_) => self.tree.point(index),
            ForgeArmor => self.armor_grid.point(index),
            Categories(_) => {
                self.current.right_index = 0;
                self.current.index = index;
                return;
            }
            _ => {}
        }
        self.current.index = index;
        self.current.candidate = None;
        if self.view() == Slots {
            self.sync_socket_part(session);
        }
        if self.view() != Status {
            self.refresh(session, catalog);
        }
    }

    pub(super) fn sync_socket_part(&mut self, session: &Session) {
        if let Some(id) = self.selected().and_then(|r| r.gear)
            && let Some(save) = session.saved()
            && let Some(part) = SLOTS
                .iter()
                .position(|slot| save.outfit.equipped.get(slot) == Some(&id))
        {
            self.socket_part = part;
        }
    }
}

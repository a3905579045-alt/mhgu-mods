//! Page stack, tab transitions and input priority for both pad and pointer.
use super::*;

impl Panels {
    pub(super) fn can_tab(&self) -> bool {
        // Some second columns use a child view for their own cursor. Stack
        // depth does not tell us whether an exclusive dialog is open.
        self.tab.is_some()
            && !self.limited
            && self.origin != host::OPEN
            && !self.stats
            && self.notice.is_none()
            && self.question.is_none()
            && !self.rename
            && (self.parents.is_empty() || self.panes().is_some())
    }
    pub(super) fn show_tab(&self, index: usize) -> bool {
        let Some(tab) = self.tab else { return false };
        if self.origin == host::OPEN || self.limited {
            return index == tab;
        }
        TABS[index].0 != System || self.origin == host::ROOT
    }
    pub(super) fn reset_focus(&mut self) {
        self.stats = false;
        self.stats_page = 0;
        self.detail_page = 0;
        self.notice = None;
        self.question = None;
        self.problem = None;
    }
    pub(super) fn root(
        &mut self,
        view: View,
        index: usize,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<()> {
        self.tab = TABS.iter().position(|&(page, _)| page == view);
        self.parents.clear();
        self.current = Cursor {
            view,
            index,
            on_right: view == Status && !self.equipment_details,
            ..Cursor::default()
        };
        self.name.clear();
        self.rename = false;
        self.socket = 0;
        self.quantity = 0;
        self.draft_preset = None;
        self.draft.clear();
        if view == Armor {
            self.draft
                .clone_from(&session.saved().ok_or("装备不可用")?.armor_appearances);
        }
        self.reset_focus();
        self.populate(session, catalog, false)
    }
    pub(super) fn push(
        &mut self,
        view: View,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<()> {
        if view == Record {
            let sets = &session.saved().ok_or("装备不可用")?.loadouts;
            let mut n = sets.len() + 1;
            loop {
                self.name = format!("我的组合 {n:02}");
                if !sets.iter().any(|s| s.name == self.name) {
                    break;
                }
                n += 1;
            }
        }
        let candidate = self.current.candidate.take();
        self.parents.push(self.current);
        self.current = Cursor {
            view,
            index: candidate.unwrap_or(0),
            ..Cursor::default()
        };
        self.reset_focus();
        if let Err(err) = self.populate(session, catalog, candidate.is_none()) {
            self.back(session, catalog)?;
            return Err(err);
        }
        Ok(())
    }
    pub(super) fn back(&mut self, session: &mut Session, catalog: &Catalog) -> Result<()> {
        if let Some(last) = self.parents.pop() {
            self.current = last;
            self.reset_focus();
            self.populate(session, catalog, false)?;
        }
        Ok(())
    }
    pub(super) fn tab_by(
        &mut self,
        step: isize,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<()> {
        if let Some(mut next) = self.tab
            && self.can_tab()
        {
            loop {
                next = circle(next, step, TABS.len());
                if self.show_tab(next) {
                    break;
                }
            }
            self.switch_tab(next, session, catalog)?;
        }
        Ok(())
    }

    // The active appearance stores parts only. Keep the chosen row while
    // editing so two named copies of the same look remain distinguishable.
    pub(super) fn navigate(
        &mut self,
        key: u32,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<u32> {
        if key == 0 {
            return Ok(host::OVERLAY);
        }
        let step = if matches!(key, UP | LEFT | L | ZL) {
            -1
        } else {
            1
        };
        if self.stats {
            if matches!(key, B | X) {
                self.stats = false;
                self.stats_page = 0;
            } else if matches!(key, LEFT | RIGHT) {
                self.stats_page = circle(self.stats_page, step, self.stats_pages(session));
            }
        } else if self.notice.is_some() {
            if matches!(key, A | B) {
                self.notice = None;
            }
        } else if let Some(question) = &mut self.question {
            match key {
                A if question.selected == ConfirmChoice::Confirm => {
                    return self.commit(session, catalog);
                }
                B | A => {
                    if matches!(
                        self.question.take().map(|q| q.command),
                        Some(Question::Wear { .. })
                    ) {
                        self.populate(session, catalog, false)?;
                    }
                }
                LEFT | RIGHT | UP | DOWN => {
                    question.selected = match question.selected {
                        ConfirmChoice::Cancel => ConfirmChoice::Confirm,
                        ConfirmChoice::Confirm => ConfirmChoice::Cancel,
                    }
                }
                _ => {}
            }
        } else if key == B && self.current.on_right && self.view() != Status {
            self.current.on_right = false;
        } else if key == B
            || key == LEFT
                && matches!(self.view(), Fitting | PickStyle | Arts(_))
                && self.rows.len() <= PAGE
        {
            if self.parents.is_empty() {
                return Ok(if self.origin == host::OPEN {
                    host::DISMISS
                } else {
                    host::PASS
                });
            }
            self.back(session, catalog)?;
        } else if matches!(key, L | R) {
            self.tab_by(step, session, catalog)?;
        } else if key == Y
            && let Some(id) = self.tuning_weapon()
        {
            self.push(Traits(id), session, catalog)?;
        } else if key == Y && matches!(self.view(), Traits(_)) {
            self.back(session, catalog)?;
        } else if key == X && self.stats_allowed(session) {
            self.stats_page = 0;
            self.stats = true;
        } else if matches!(key, ZL | ZR) && self.pane_labels().is_some() {
            self.focus_side(key == ZR, session, catalog)?;
        } else if self.view() == Status && matches!(key, LEFT | RIGHT) {
            self.current.on_right = key == RIGHT;
        } else if self.current.on_right && matches!(self.view(), Categories(_)) {
            match key {
                A => return self.confirm(session, catalog),
                LEFT | RIGHT | UP | DOWN => {
                    self.current.right_index = list_step(
                        self.current.right_index,
                        key,
                        step,
                        self.category_rows.len(),
                    );
                }
                _ => {}
            }
        } else if self.current.on_right {
            self.inspect_skill(key, step);
        } else if key == A || key == RIGHT && matches!(self.view(), Armor | Style) {
            return self.confirm(session, catalog);
        } else {
            match (self.view(), key) {
                (ForgeArmor, UP | DOWN | LEFT | RIGHT) => {
                    if let Some(index) = self.armor_grid.navigate(self.current.index, key, step) {
                        self.current.index = index;
                        self.refresh(session, catalog);
                    }
                }
                (Tree(_), UP | DOWN | LEFT | RIGHT | ZL | ZR) => {
                    if self.move_tree(key, step) {
                        self.refresh(session, catalog);
                    }
                }
                (System, Y) => self.push(Help, session, catalog)?,
                (Help, Y) => self.back(session, catalog)?,
                (Style, X | Y) => return self.edit_art(key, session, catalog),
                (Status, UP | DOWN) => self.move_part(step),
                (Sets, Y) => self.push(Record, session, catalog)?,
                (Record, Y) => self.rename = true,
                (Armor, X) => {
                    self.current.candidate = None;
                    self.draft.clear();
                    self.draft_preset = None;
                    self.refresh(session, catalog);
                }
                (Armor, Y)
                    if session
                        .saved()
                        .is_some_and(|s| s.armor_appearances != self.draft) =>
                {
                    return self.commit(session, catalog);
                }
                (WeaponLook, X) => {
                    self.current.index = 0;
                    self.refresh(session, catalog);
                }
                (Jewels, Y) => {
                    if let Some(i) = self.rows.iter().position(|r| {
                        matches!(
                            r.intent,
                            Intent::Commit(Command::Socket { jewel: None, .. })
                        )
                    }) {
                        self.current.index = i;
                        self.refresh(session, catalog);
                    }
                }
                (Sale, X | LEFT | RIGHT | UP | DOWN) => {
                    let limit = self.sale_info(session)?.1;
                    self.quantity = if key == X {
                        if self.quantity == limit { 1 } else { limit }
                    } else {
                        self.quantity
                            .saturating_add_signed(if matches!(key, UP | DOWN) {
                                -(step as i32) * 10
                            } else {
                                step as i32
                            })
                            .clamp(1, limit)
                    };
                    self.populate(session, catalog, false)?;
                }
                (
                    Workshop(_, Operation::UpgradeArmor) | Modify(..) | Craft(_) | MakeJewels,
                    ZL | ZR,
                ) => {
                    let n = self.changes(session, catalog).len().max(1).div_ceil(6);
                    self.detail_page = circle(self.detail_page, step, n);
                }
                (_, UP | DOWN | LEFT | RIGHT) => {
                    let len = self.rows.len();
                    if len == 0 {
                        return Ok(host::OVERLAY);
                    }
                    let i = self.current.index;
                    let new = list_step(i, key, step, len);
                    self.select_row(new, session, catalog);
                }
                _ => {}
            }
        }
        Ok(host::OVERLAY)
    }
}

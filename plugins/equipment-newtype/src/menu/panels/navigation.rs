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
        self.socket_item = None;
        self.socket_part = index;
        self.jewel_filter = 0;
        self.box_filter = 0;
        self.box_item = None;
        self.armor_set_tryon = false;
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
        if view == Slots {
            self.socket_part = if self.view() == BoxMenu {
                self.box_item
                    .and_then(|id| {
                        session.saved().and_then(|save| {
                            SLOTS
                                .iter()
                                .position(|slot| save.outfit.equipped.get(slot) == Some(&id))
                        })
                    })
                    .unwrap_or_else(|| self.parent(Equipment))
            } else {
                self.parent(Equipment)
            };
        }
        if view == Jewels {
            self.jewel_filter = 0;
        }
        self.parents.push(self.current);
        self.current = Cursor {
            view,
            index: candidate.unwrap_or(0),
            ..Cursor::default()
        };
        self.armor_set_tryon = false;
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
    fn apply_sort(&mut self, session: &mut Session, catalog: &Catalog) -> Result<()> {
        self.current.on_right = false;
        self.current.index = 0;
        self.populate(session, catalog, false)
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
                && (matches!(self.view(), Actions | Slots)
                    || matches!(self.view(), Fitting | ArmorSets | PickStyle | Arts(_) | Jewels)
                        && self.rows.len() <= PAGE)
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
        } else if (key == DIRECT_RANGED
            || key == LEFT
                && self.view() == Equipment
                && !self.current.on_right
                && self.slot() == Slot::Weapon)
            && self.ranged_title(session).is_some()
            && self.stats_allowed(session)
        {
            self.stats_page = usize::from(!self.status_overview());
            self.stats = true;
        } else if key == Y && matches!(self.view(), Box | Replace | Stock) {
            if self.next_sort() {
                self.apply_sort(session, catalog)?;
            }
        } else if self.view() == Box
            && (BOX_FILTER_BASE..BOX_FILTER_BASE + paint::box_page::BOX_FILTERS.len() as u32)
                .contains(&key)
        {
            self.box_filter = (key - BOX_FILTER_BASE) as u8;
            self.current.index = 0;
            self.populate(session, catalog, false)?;
        } else if self.view() == Stock
            && (STOCK_FILTER_BASE..STOCK_FILTER_BASE + self.sort_modes().len() as u32)
                .contains(&key)
        {
            self.current.sort = (key - STOCK_FILTER_BASE) as u8;
            self.apply_sort(session, catalog)?;
        } else if self.view() == Replace
            && (REPLACE_SORT_BASE..REPLACE_SORT_BASE + self.sort_modes().len() as u32)
                .contains(&key)
        {
            self.current.sort = (key - REPLACE_SORT_BASE) as u8;
            self.apply_sort(session, catalog)?;
        } else if self.view() == Jewels && (JEWEL_FILTER_BASE..JEWEL_FILTER_BASE + 5).contains(&key)
        {
            self.current.on_right = false;
            self.jewel_filter = (key - JEWEL_FILTER_BASE) as u8;
            self.current.index = 0;
            self.populate(session, catalog, false)?;
        } else if self.view() == Equipment
            && (DIRECT_SOCKET_BASE..DIRECT_SOCKET_BASE + 0x100).contains(&key)
        {
            let code = (key - DIRECT_SOCKET_BASE) as usize;
            let part = (code >> 4).min(SLOTS.len() - 1);
            let hole = (code & 0xf) as u16;
            if let Some(&id) = session
                .saved()
                .and_then(|s| s.outfit.equipped.get(&SLOTS[part]))
            {
                self.current.on_right = false;
                self.current.index = part;
                self.socket_part = part;
                self.push(Slots, session, catalog)?;
                if let Some(pos) = self.rows.iter().position(|r| {
                    r.gear == Some(id) && matches!(r.intent, Intent::Hole(h) if h == hole)
                }) {
                    self.current.index = pos;
                    self.sync_socket_part(session);
                    self.refresh(session, catalog);
                    return self.confirm(session, catalog);
                }
            }
        } else if self.view() == Sale && (SALE_STEP_BASE..SALE_STEP_BASE + 4).contains(&key) {
            let limit = self.sale_info(session)?.1;
            let delta: i32 = match key - SALE_STEP_BASE {
                0 => -10,
                1 => -1,
                2 => 1,
                _ => 10,
            };
            self.quantity = self.quantity.saturating_add_signed(delta).clamp(1, limit);
            self.populate(session, catalog, false)?;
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
                        self.category_rows().len(),
                    );
                }
                _ => {}
            }
        } else if self.current.on_right {
            self.inspect_skill(key, step);
        } else if key == A || key == RIGHT && matches!(self.view(), Armor | Style | Slots) {
            return self.confirm(session, catalog);
        } else {
            match (self.view(), key) {
                (Equipment, RIGHT) if self.slot() == Slot::Weapon => {
                    self.push(Actions, session, catalog)?
                }
                (Equipment, RIGHT) => self.push(Replace, session, catalog)?,
                (Equipment, Y) if self.has_sockets => self.push(Slots, session, catalog)?,
                (Slots, Y) => {
                    if let Some(row) = self.selected()
                        && let (Some(item), Intent::Hole(hole)) = (row.gear, &row.intent)
                    {
                        if row.jewel.is_some() {
                            let cmd = Command::Socket {
                                item,
                                socket: *hole,
                                jewel: None,
                            };
                            self.preview = Some(session.preview(cmd, &self.game)?);
                            return self.commit(session, catalog);
                        } else if self.has_equipped_jewels(session) {
                            let preview =
                                session.preview(Command::ClearSockets(None), &self.game)?;
                            self.preview = Some(preview);
                            self.question = Some(ConfirmModal::new(
                                "transaction",
                                Question::Confirm("卸下全部已装备的装饰品？".into()),
                                Version(session.revision()),
                            ));
                        }
                    }
                }
                (Box, ZL | ZR) => {
                    self.box_filter = circle(
                        usize::from(self.box_filter),
                        step,
                        paint::box_page::BOX_FILTERS.len(),
                    ) as u8;
                    self.current.index = 0;
                    self.populate(session, catalog, false)?;
                }
                (Box, UP | DOWN | LEFT | RIGHT) => {
                    let len = self.rows.len();
                    if len > 0 {
                        let next = focus::grid_step(
                            self.current.index,
                            key,
                            paint::box_page::BOX_COLS,
                            len,
                        );
                        self.select_row(next, session, catalog);
                    }
                }
                (Stock, UP | DOWN | LEFT | RIGHT) => {
                    let len = self.rows.len();
                    if len > 0 {
                        let next = focus::grid_step(
                            self.current.index,
                            key,
                            paint::decorations::STOCK_COLS,
                            len,
                        );
                        self.select_row(next, session, catalog);
                    }
                }
                (Categories(Section::Weapons), UP | DOWN | LEFT | RIGHT) => {
                    let len = self.rows.len();
                    if len > 0 {
                        let i = self.current.index;
                        let next = match key {
                            LEFT => {
                                if i % 2 == 1 {
                                    i - 1
                                } else if i + 1 < len {
                                    i + 1
                                } else {
                                    i
                                }
                            }
                            RIGHT => {
                                if i % 2 == 0 && i + 1 < len {
                                    i + 1
                                } else if i % 2 == 1 {
                                    i - 1
                                } else {
                                    i
                                }
                            }
                            UP => {
                                if i >= 2 {
                                    i - 2
                                } else {
                                    let col = i % 2;
                                    let last_row = (len - 1) / 2;
                                    (last_row * 2 + col).min(len - 1)
                                }
                            }
                            DOWN => {
                                if i + 2 < len {
                                    i + 2
                                } else {
                                    (i % 2).min(len - 1)
                                }
                            }
                            _ => i,
                        };
                        self.select_row(next, session, catalog);
                    }
                }
                (ForgeArmor, Y) => {
                    self.armor_set_tryon = !self.armor_set_tryon;
                    self.refresh(session, catalog);
                }
                (ForgeArmor, UP | DOWN | LEFT | RIGHT | ZL | ZR) => {
                    if let Some(index) = self.armor_grid.navigate(self.current.index, key, step) {
                        self.current.index = index;
                        self.refresh(session, catalog);
                    }
                }
                (Tree(_), Y) => {
                    if self.jump_tree_ready(session, catalog) {
                        self.refresh(session, catalog);
                    } else {
                        self.notice = Some("当前没有可直接制作或派生的装备".into());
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
                (Armor, Y) if self.current.index < 5 => {
                    let slot = SLOTS[self.current.index + 1];
                    if self.draft.contains_key(&slot) {
                        self.current.candidate = None;
                        self.draft.remove(&slot);
                        self.draft_preset = None;
                        self.preview = Some(session.preview(
                            Command::ArmorAppearances(self.draft.clone()),
                            &self.game,
                        )?);
                        return self.commit(session, catalog);
                    }
                }
                (Armor, X) if !self.draft.is_empty() => {
                    self.current.candidate = None;
                    self.draft.clear();
                    self.draft_preset = None;
                    self.preview = Some(session.preview(
                        Command::ArmorAppearances(ArmorAppearances::new()),
                        &self.game,
                    )?);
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
                        return self.confirm(session, catalog);
                    } else if self.socket_cap > 1 {
                        let cap = self.socket_cap as u8;
                        let next = if self.jewel_filter == 0 {
                            cap
                        } else if self.jewel_filter > 1 {
                            self.jewel_filter - 1
                        } else {
                            0
                        };
                        self.jewel_filter = next;
                        self.current.index = 0;
                        self.populate(session, catalog, false)?;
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
                    Workshop(_, Operation::UpgradeArmor) | Modify(..) | Craft(_) | MakeJewels(_),
                    ZL | ZR,
                ) => {
                    let n = self.changes.len().max(1).div_ceil(6);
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

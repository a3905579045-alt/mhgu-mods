//! Translate hits from the last published frame into the same focus, preview
//! and confirmation paths as the pad. Never commit an item by its screen index.
use super::*;
use mhgu_ui::pointer::{Event, Target};

pub(in crate::menu) fn back(event: Event) -> bool {
    matches!(event, Event::Back | Event::Click(Target::Button(B)))
}

impl Model {
    // Both panes stay visible. Moving between them transfers focus without
    // accepting a preview. Clicks and wheel events then use normal row input.
    fn focus_pane(
        &mut self,
        target: Target,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<Target> {
        match target {
            Target::Secondary(i)
                if matches!(
                    self.view(),
                    Armor | Fitting | ArmorSets | ArmorPresets | Style | PickStyle | Arts(_)
                ) =>
            {
                self.focus_side(true, session, catalog)?;
                Ok(Target::Row(i))
            }
            Target::Row(_) => {
                self.focus_side(false, session, catalog)?;
                Ok(target)
            }
            Target::Secondary(_) => {
                self.focus_side(true, session, catalog)?;
                Ok(target)
            }
            _ => Ok(target),
        }
    }

    pub(super) fn point(
        &mut self,
        event: Event,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<Effect> {
        let clicked = matches!(event, Event::Click(_));
        let target = match event {
            Event::Back => return self.navigate(B, session, catalog),
            Event::Wheel(direction, target) => {
                if self.stats {
                    return self.navigate(
                        if direction < 0 { LEFT } else { RIGHT },
                        session,
                        catalog,
                    );
                }
                if self.notice.is_some() || self.question.is_some() {
                    return Ok(Effect::Redraw);
                }
                target
                    .map(|t| self.focus_pane(t, session, catalog))
                    .transpose()?;
                let (prev, next) = match self.view() {
                    Sale => (RIGHT, LEFT),
                    Box | Stock if !self.current.on_right => (UP, DOWN),
                    ForgeArmor if self.armor_grid.lines.len() > PAGE => (ZL, ZR),
                    Tree(_) | ForgeArmor => (UP, DOWN),
                    Categories(Section::Weapons) if !self.current.on_right => (UP, DOWN),
                    Categories(_) if self.current.on_right && self.category_rows().len() > PAGE => {
                        (LEFT, RIGHT)
                    }
                    _ if self.current.on_right => (UP, DOWN),
                    Modify(_, Operation::Augment) => (UP, DOWN),
                    _ if self.rows.len() > PAGE => (LEFT, RIGHT),
                    _ => (UP, DOWN),
                };
                return self.navigate(if direction < 0 { prev } else { next }, session, catalog);
            }
            Event::Click(t) | Event::Hover(t) => self.focus_pane(t, session, catalog)?,
        };
        match target {
            Target::Button(key) => return self.navigate(key, session, catalog),
            Target::Tab(i)
                if self.can_tab() && Some(i) != self.tab && i < TABS.len() && self.show_tab(i) =>
            {
                self.switch_tab(i, session, catalog)?;
            }
            Target::Tab(_) => {}
            Target::Choice(cancel) => {
                let Some(question) = &mut self.question else {
                    return Ok(Effect::Redraw);
                };
                question.selected = if cancel {
                    ConfirmChoice::Cancel
                } else {
                    ConfirmChoice::Confirm
                };
                if clicked {
                    return self.navigate(A, session, catalog);
                }
            }
            Target::Secondary(i) if matches!(self.view(), Categories(_)) => {
                if i < self.category_rows().len() {
                    self.current.right_index = i;
                    if clicked {
                        return self.navigate(A, session, catalog);
                    }
                }
            }
            Target::Secondary(i) => {
                if i < self.skill_rows.len() {
                    self.current.right_index = i;
                    if clicked {
                        self.inspect_skill(A, 1);
                    }
                }
            }
            Target::Select(i) | Target::Row(i) => {
                if i < self.rows.len() {
                    self.select_row(i, session, catalog);
                    if clicked && matches!(target, Target::Row(_)) {
                        let key = if self.view() == Record { Y } else { A };
                        return self.navigate(key, session, catalog);
                    }
                }
            }
        }
        Ok(Effect::Redraw)
    }
}

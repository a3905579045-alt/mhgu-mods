//! One cue per completed game-thread interaction, including pointer events
//! that both move focus and confirm a row. Rendering never requests audio.
use super::*;
use mhgu_sdk::sound::MenuSound;
use mhgu_ui::pointer::{Event, Target};

#[derive(PartialEq, Eq)]
pub(super) struct State {
    cursor: Cursor,
    tab: Option<usize>,
    revision: u64,
    quantity: u32,
    detail_page: usize,
    stats_page: usize,
    route: usize,
    stats: bool,
    question: bool,
    cancel: bool,
    notice: bool,
    editing: bool,
    has_look: bool,
    box_filter: u8,
    armor_set_tryon: bool,
}

impl Model {
    pub(super) fn feedback_state(&self) -> State {
        State {
            cursor: self.current,
            tab: self.tab,
            revision: self.saved_revision,
            quantity: self.quantity,
            detail_page: self.detail_page,
            stats_page: self.stats_page,
            route: self.tree.choice,
            stats: self.stats,
            question: self.question.is_some(),
            cancel: self.cancel_selected(),
            notice: self.notice.is_some(),
            editing: self.keyboard.is_some(),
            has_look: !self.draft.is_empty(),
            box_filter: self.box_filter,
            armor_set_tryon: self.armor_set_tryon,
        }
    }

    pub(super) fn feedback(
        &self,
        before: State,
        key: u32,
        pointer: Option<Event>,
        result: &Result<Effect>,
    ) -> Option<MenuSound> {
        use MenuSound::{Back, Confirm, Page, Reject};
        match result {
            // GU plays the exit cue when its dispatcher receives B.
            Ok(Effect::Back) => return None,
            Err(_) => return Some(Reject),
            _ => {}
        }
        let key = match pointer {
            Some(Event::Back | Event::Click(Target::Choice(true))) => B,
            Some(Event::Click(Target::Button(button))) => button,
            Some(Event::Click(Target::Row(_) | Target::Choice(false) | Target::Secondary(_))) => A,
            Some(_) => 0,
            None => key,
        };
        if matches!(result, Ok(Effect::Dismiss)) {
            return Some(if key == B { Back } else { Confirm });
        }
        let after = self.feedback_state();
        if before == after {
            if key == A
                && !self.current.on_right
                && !self.stats
                && self.selected().is_some_and(|row| row.disabled)
            {
                return Some(Reject);
            }
            return None;
        }
        if before.stats_page != after.stats_page && after.stats {
            return Some(Page);
        }
        if key == B
            || before.stats
            || before.notice
            || before.cursor.view == Help
            || before.question
                && before.cancel
                && !after.question
                && before.revision == after.revision
        {
            return Some(Back);
        }
        if before.revision != after.revision || matches!(key, A | X | Y) {
            return Some(Confirm);
        }
        if before.tab != after.tab
            || before.detail_page != after.detail_page
            || before.route != after.route
            || before.box_filter != after.box_filter
            || before.cursor.sort != after.cursor.sort
        {
            return Some(Page);
        }
        if (matches!(key, LEFT | RIGHT) || matches!(pointer, Some(Event::Wheel(..))))
            && before.cursor.view == after.cursor.view
            && !matches!(self.view(), Tree(_) | ForgeArmor | Box | Stock)
        {
            let page = |cursor: Cursor| {
                if cursor.on_right && matches!(cursor.view, Categories(_)) {
                    cursor.right_index / PAGE
                } else {
                    cursor.index / PAGE
                }
            };
            if page(before.cursor) != page(after.cursor) {
                return Some(Page);
            }
        }
        Some(MenuSound::Cursor)
    }
}

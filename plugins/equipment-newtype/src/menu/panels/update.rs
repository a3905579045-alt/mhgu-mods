//! One transaction per message, regardless of the input device.
//! Only the runtime opens external editors, plays feedback and publishes frames.
use super::*;
use crate::extensions::{Page, Response};
use alloc::ffi::CString;
use mhgu_sdk::keyboard::Error;
use mhgu_ui::pointer::Event;

pub(crate) enum Msg {
    Open { origin: u32, flags: u32 },
    Reprice,
    Press(u32),
    Pointer(Event),
    Dialog(Result<Response>),
    Edited,
    Text(u64, core::result::Result<Option<String>, Error>),
}

pub(super) enum Effect {
    Redraw,
    Ignore,
    Dismiss,
    Back,
    Dialog(Page),
    Keyboard(CString, String, u16),
}

impl Effect {
    pub(super) fn preset_name(initial: String) -> Self {
        Self::Keyboard(c"组合名称".into(), initial, NAME_LIMIT)
    }
}

impl Model {
    pub(super) fn update(
        &mut self,
        msg: Msg,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<Effect> {
        if self.limited && self.origin != host::STATUS && !matches!(msg, Msg::Open { .. }) {
            let back = matches!(msg, Msg::Press(B))
                || matches!(msg, Msg::Pointer(event) if pointer::back(event));
            return Ok(if !back {
                Effect::Redraw
            } else if self.origin == host::OPEN {
                Effect::Dismiss
            } else {
                Effect::Back
            });
        }
        match msg {
            Msg::Open { origin, flags } => {
                self.origin = origin;
                self.active = true;
                self.equipment_details =
                    origin == host::STATUS && flags & host::EQUIPMENT_DETAILS != 0;
                self.saved_revision = session.revision();
                self.limited = !session.place().may_edit();
                let start = match origin {
                    host::OPEN => System,
                    host::STATUS => Status,
                    host::SMITHY | host::SHOP => Forge,
                    host::ROOT if flags & host::EQUIPMENT_SETS != 0 => Sets,
                    host::ROOT if flags & host::STYLE_AND_ARTS != 0 => Style,
                    _ => Equipment,
                };
                self.root(start, 0, session, catalog)?;
            }
            Msg::Reprice => {
                self.question = None;
                self.notice = None;
                self.refresh(session, catalog);
            }
            Msg::Press(key) => return self.navigate(key, session, catalog),
            Msg::Pointer(event) => return self.point(event, session, catalog),
            Msg::Dialog(Ok(Response::Keyboard(title, initial, limit))) => {
                return Ok(Effect::Keyboard(title, initial, limit));
            }
            Msg::Dialog(reply) => {
                self.dialog = None;
                if let Response::Commit(command) = reply? {
                    // The box may still have a try-on preview for another action.
                    self.preview = Some(session.preview(command, &self.game)?);
                    return self.commit(session, catalog);
                }
            }
            Msg::Edited => {}
            Msg::Text(revision, value) => {
                return self.submit_text(revision, value, session, catalog);
            }
        }
        Ok(Effect::Redraw)
    }
}

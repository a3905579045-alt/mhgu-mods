//! The game-thread boundary. Sample input once, update the model, then
//! execute the requested effect and publish a read-only frame to Forge.
use super::*;
use crate::extensions::Response;
use mhgu_sdk::sound::MenuSound;

impl Model {
    fn refresh_status(&mut self) -> bool {
        let current = self.view() == Status
            || (self.stats && matches!(self.view(), Equipment | Slots | Record | Forge));
        let live = if current {
            host::status_values()
        } else {
            self.native.map(|v| v.stats)
        };
        let vitals = if self.stats || self.status_overview() {
            self.native
                .map(|v| (v.health, v.stamina))
                .or_else(host::vitals)
        } else {
            None
        };
        let changed = self.live != live || self.vitals != vitals;
        self.live = live;
        self.vitals = vitals;
        changed
    }

    fn update_fitting(&self, session: &Session) {
        let fitting = matches!(
            self.view(),
            Box | BoxMenu
                | Armor
                | ArmorSets
                | ArmorMenu(_)
                | Fitting
                | ArmorPresets
                | WeaponLook
                | Replace
                | Sets
                | SetMenu
                | AugmentGroups(_)
                | Modify(..)
                | Workshop(..)
                | Craft(_)
                | ForgeArmor
                | Tree(_)
                | Traits(_)
        );
        crate::game::preview(if fitting || self.removing().is_some() {
            self.snapshot(session)
        } else {
            None
        });
    }

    pub(crate) fn close(&mut self, session: &mut Session) {
        if self.open() {
            session.cancel();
            if self.origin != host::STATUS {
                crate::game::preview(None);
            }
            let icons = core::mem::take(&mut self.icons);
            self.reset();
            self.icons = icons;
            overlay::hide();
        }
    }

    fn redraw(&self, session: &mut Session, catalog: &Catalog) {
        let data = self.data(session, catalog);
        overlay::show(ui::view(self, &data), self.dialog.clone());
    }

    pub(crate) fn input(
        &mut self,
        session: &mut Session,
        catalog: &Catalog,
        event: u32,
        keys: u32,
        flags: u32,
    ) -> u32 {
        session.set_place(place(flags));
        let changed = self.saved_revision != session.revision();
        let free = overlay::free_crafting();
        let repriced = free != self.game.free_crafting;
        self.game.free_crafting = free;
        let pointer = overlay::pointer(keys != 0 || event != host::INPUT || changed || repriced);
        let key = [B, A, X, Y, L, R, ZL, ZR, UP, DOWN, LEFT, RIGHT]
            .into_iter()
            .find(|k| keys & k != 0)
            .unwrap_or(0);
        let msg = if event != host::INPUT || changed {
            let origin = if event == host::INPUT {
                self.origin
            } else {
                event
            };
            Msg::Open { origin, flags }
        } else if self.keyboard.is_some() {
            let Some(msg) = self.poll_keyboard(keys, pointer) else {
                overlay::touch();
                return host::OVERLAY;
            };
            msg
        } else if let Some(dialog) = &self.dialog {
            if key == B || pointer.is_some_and(pointer::back) {
                Msg::Dialog(Ok(Response::Close))
            } else if let Some(reply) = dialog.poll(key) {
                Msg::Dialog(reply)
            } else {
                overlay::touch();
                return host::OVERLAY;
            }
        } else if !repriced && keys == 0 && pointer.is_none() {
            if self.refresh_status() {
                self.redraw(session, catalog);
            } else {
                overlay::touch();
            }
            return host::OVERLAY;
        } else if repriced
            && self.selected().and_then(Entry::recipe).is_some()
            && !matches!(
                self.question.as_ref().map(|q| &q.command),
                Some(Question::Wear { .. })
            )
        {
            Msg::Reprice
        } else if let Some(event) = pointer {
            Msg::Pointer(event)
        } else {
            Msg::Press(key)
        };
        self.dispatch(msg, session, catalog)
    }

    pub(crate) fn dispatch(&mut self, msg: Msg, session: &mut Session, catalog: &Catalog) -> u32 {
        let (key, pointer) = match &msg {
            Msg::Press(key) => (*key, None),
            Msg::Pointer(event) => (0, Some(*event)),
            _ => (0, None),
        };
        let opening = matches!(
            msg,
            Msg::Open {
                origin: host::OPEN,
                ..
            }
        ) && !self.active;
        let before = self.feedback_state();
        let result = match self.update(msg, session, catalog) {
            Ok(Effect::Ignore) => return host::OVERLAY,
            Ok(Effect::Keyboard(title, initial, limit)) => self
                .request_input(title, initial, limit)
                .map(|()| Effect::Redraw)
                .inspect_err(|_| self.dialog = None),
            Ok(Effect::Dialog(page)) => {
                self.dialog = Some(Arc::new(overlay::Dialog::new(page)));
                Ok(Effect::Redraw)
            }
            result => result,
        };
        if opening && result.is_ok() {
            MenuSound::Open.play();
        } else if (key != 0 || pointer.is_some())
            && let Some(sound) = self.feedback(before, key, pointer, &result)
        {
            sound.play();
        }
        match result {
            Ok(Effect::Back) => {
                self.close(session);
                return if pointer.is_some() {
                    host::BACK
                } else {
                    host::PASS
                };
            }
            Ok(Effect::Dismiss) => {
                self.close(session);
                return host::DISMISS;
            }
            Err(error) => self.notice = Some(error),
            _ => {}
        }
        self.saved_revision = session.revision();
        self.refresh_status();
        if self.origin != host::STATUS {
            self.update_fitting(session);
        }
        self.redraw(session, catalog);
        host::OVERLAY
    }
}

//! One keyboard request holds its original target until submission or cancellation.
use super::*;
use alloc::ffi::CString;
use equipment_newtype_core::character::valid_name;
use mhgu_sdk::keyboard::{Error, Inline, Update};
use mhgu_ui::pointer::{Event, Target};

enum Keyboard {
    Inline(CString, Inline),
    System(Option<(CString, String)>),
}

pub(super) struct TextInput {
    revision: u64,
    limit: u16,
    keyboard: Keyboard,
}

impl TextInput {
    pub(super) fn inline(&self) -> Option<(&str, &str, u16)> {
        let Keyboard::Inline(title, editor) = &self.keyboard else {
            return None;
        };
        Some((title.to_str().ok()?, editor.text(), self.limit))
    }
}

fn message(error: Error, extension: bool) -> &'static str {
    match error {
        Error::InvalidText if extension => "输入内容无效",
        Error::InvalidText => "组合名称无效",
        Error::Unavailable => "无法打开输入键盘",
    }
}

impl Model {
    pub(super) fn request_input(
        &mut self,
        title: CString,
        initial: String,
        limit: u16,
    ) -> Result<()> {
        // Recomp only supports GU's inline keyboard. Switch owns the screen
        // until its system keyboard returns outside the runtime lock.
        let keyboard = if mhgu_sdk::mouse::available() {
            let editor =
                Inline::open(&initial, limit).map_err(|e| message(e, self.dialog.is_some()))?;
            Keyboard::Inline(title, editor)
        } else {
            Keyboard::System(Some((title, initial)))
        };
        self.keyboard = Some(TextInput {
            revision: self.saved_revision,
            limit,
            keyboard,
        });
        Ok(())
    }

    pub(crate) fn take_rename(&mut self) -> Option<(CString, u16, String, u64)> {
        let input = self.keyboard.as_mut()?;
        let Keyboard::System(request) = &mut input.keyboard else {
            return None;
        };
        let (title, initial) = request.take()?;
        Some((title, input.limit, initial, input.revision))
    }

    pub(super) fn poll_keyboard(&mut self, keys: u32, pointer: Option<Event>) -> Option<Msg> {
        let input = self.keyboard.as_mut()?;
        let Keyboard::Inline(_, editor) = &mut input.keyboard else {
            return None;
        };
        let cancel = keys & B != 0 || pointer.is_some_and(pointer::back);
        let submit = keys & A != 0 || pointer == Some(Event::Click(Target::Button(A)));
        let value = match editor.poll() {
            _ if cancel => Ok(None),
            Err(error) => Err(error),
            Ok(Update::Cancelled) => Ok(None),
            Ok(Update::Submitted) => Ok(Some(editor.text().into())),
            Ok(_) if submit => Ok(Some(editor.text().into())),
            Ok(Update::Changed) => return Some(Msg::Edited),
            Ok(Update::Idle) => return None,
        };
        Some(Msg::Text(input.revision, value))
    }

    pub(super) fn submit_text(
        &mut self,
        revision: u64,
        value: core::result::Result<Option<String>, Error>,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<Effect> {
        let Some(input) = self
            .keyboard
            .take_if(|request| request.revision == revision)
        else {
            return Ok(Effect::Ignore);
        };
        let limit = input.limit;
        drop(input);
        if !self.active || session.revision() != revision || !session.place().may_edit() {
            self.dialog = None;
            return Ok(Effect::Ignore);
        }
        let result = match (value, &self.dialog) {
            (Ok(None), _) => {
                self.dialog = None;
                Ok(())
            }
            (Err(error), dialog) => Err(message(error, dialog.is_some()).into()),
            (Ok(Some(text)), None) => self.save_preset_name(&text, session, catalog),
            (Ok(Some(text)), Some(dialog)) => {
                if text.chars().any(char::is_control)
                    || text.encode_utf16().count() > usize::from(limit)
                {
                    Err("输入内容无效".into())
                } else {
                    dialog.resume(text);
                    Ok(())
                }
            }
        };
        if result.is_err() {
            self.dialog = None;
            self.refresh(session, catalog);
        }
        result.map(|()| Effect::Redraw)
    }

    fn save_preset_name(
        &mut self,
        text: &str,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<()> {
        if !valid_name(text) {
            return Err("组合名称无效".into());
        }
        let name = text.trim().into();
        let command = match self.view() {
            Record => {
                self.name = name;
                self.refresh(session, catalog);
                return Ok(());
            }
            SetMenu => Command::RenamePreset {
                index: self.parent(Sets),
                name,
            },
            ArmorPresets | ArmorMenu(_) => {
                let (index, parts) = if let ArmorMenu(i) = self.view() {
                    let presets = &session.saved().ok_or("装备不可用")?.armor_presets;
                    (
                        Some(i),
                        presets.get(i).ok_or("找不到幻化组合")?.parts.clone(),
                    )
                } else {
                    (None, self.draft.clone())
                };
                Command::SaveArmorPreset {
                    index,
                    preset: ArmorPreset { name, parts },
                }
            }
            _ => return Err("预览已过期".into()),
        };
        let edit = session.preview(command, &self.game)?;
        session.confirm(&edit, &mut self.game)?;
        self.saved_revision = session.revision();
        if self.view() == ArmorPresets {
            self.draft_preset = session
                .saved()
                .and_then(|s| s.armor_presets.len().checked_sub(1));
            self.populate(session, catalog, true)
        } else {
            self.back(session, catalog)
        }
    }
}

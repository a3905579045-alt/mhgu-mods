//! System keyboard handoff and preset naming.
use super::*;
use mhgu_sdk::keyboard::{Error, Update};
use mhgu_ui::pointer::{Event, Target};

pub(crate) const NAME_LIMIT: u16 = 12;

pub(super) fn message(error: Error) -> &'static str {
    match error {
        Error::InvalidText => "组合名称无效",
        Error::Unavailable => "无法打开输入键盘",
    }
}

impl Panels {
    pub(super) fn save_armor_name(
        &mut self,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<()> {
        let presets = &session.saved().ok_or("装备不可用")?.armor_presets;
        let (index, parts) = match self.view() {
            ArmorMenu(i) => (
                Some(i),
                presets.get(i).ok_or("找不到幻化组合")?.parts.clone(),
            ),
            ArmorPresets => (None, self.draft.clone()),
            _ => return Err("预览已过期".into()),
        };
        let preset = ArmorPreset {
            name: self.name.clone(),
            parts,
        };
        let edit = session.preview(Command::SaveArmorPreset { index, preset }, &self.game)?;
        session.confirm(&edit, &mut self.game)?;
        self.saved_revision = session.revision();
        if index.is_some() {
            self.back(session, catalog)
        } else {
            self.draft_preset = session
                .saved()
                .and_then(|s| s.armor_presets.len().checked_sub(1));
            self.populate(session, catalog, true)
        }
    }

    pub(super) fn save_preset_name(
        &mut self,
        session: &mut Session,
        catalog: &Catalog,
    ) -> Result<()> {
        let index = self.parent(Sets);
        let edit = session.preview(
            Command::RenamePreset {
                index,
                name: self.name.clone(),
            },
            &self.game,
        )?;
        session.confirm(&edit, &mut self.game)?;
        self.saved_revision = session.revision();
        self.back(session, catalog)
    }

    pub(crate) fn take_rename(&mut self) -> Option<(String, u64)> {
        core::mem::take(&mut self.rename).then(|| (self.name.clone(), self.saved_revision))
    }

    pub(super) fn edit_name(
        &mut self,
        keys: u32,
        pointer: Option<Event>,
        session: &mut Session,
        catalog: &Catalog,
    ) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let cancel = keys & B != 0 || pointer.is_some_and(pointer::back);
        let submit = keys & A != 0 || pointer == Some(Event::Click(Target::Button(A)));
        let value = match editor.poll() {
            _ if cancel => Ok(None),
            Err(error) => Err(error),
            Ok(Update::Cancelled) => Ok(None),
            Ok(Update::Submitted) => Ok(Some(editor.text().into())),
            Ok(_) if submit => Ok(Some(editor.text().into())),
            Ok(Update::Changed) => {
                overlay::show(self.paint(session, catalog));
                return;
            }
            Ok(Update::Idle) => {
                overlay::touch();
                return;
            }
        };
        self.editor = None;
        self.renamed(self.saved_revision, value, session, catalog);
    }

    pub(crate) fn renamed(
        &mut self,
        revision: u64,
        value: core::result::Result<Option<String>, Error>,
        session: &mut Session,
        catalog: &Catalog,
    ) {
        if !self.active
            || !matches!(self.view(), Record | SetMenu | ArmorPresets | ArmorMenu(_))
            || session.revision() != revision
        {
            return;
        }
        match value {
            Ok(Some(name))
                if !name.trim().is_empty()
                    && !name.chars().any(char::is_control)
                    && name.encode_utf16().count() <= usize::from(NAME_LIMIT) =>
            {
                self.name = name.trim().into();
                if self.view() == Record {
                    self.refresh(session, catalog);
                } else if self.view() == SetMenu {
                    if let Err(error) = self.save_preset_name(session, catalog) {
                        self.refresh(session, catalog);
                        self.notice = Some(error);
                    }
                } else if let Err(error) = self.save_armor_name(session, catalog) {
                    self.refresh(session, catalog);
                    self.notice = Some(error);
                }
            }
            Ok(None) => {}
            Ok(Some(_)) => self.notice = Some(message(Error::InvalidText).into()),
            Err(error) => self.notice = Some(message(error).into()),
        }
        overlay::show(self.paint(session, catalog));
    }
}

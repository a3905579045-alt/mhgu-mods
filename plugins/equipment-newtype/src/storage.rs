//! The host owns mounting and file replacement. Only this plugin understands the payload.
use equipment_newtype_core::{
    Result,
    character::Save,
    save::{self, FILE_LIMIT},
    session::Session,
};
use mhgu_sdk::equipment_session as host;

pub fn read(slot: u32, id: u64) -> Result<Option<Save>> {
    let get = |part| host::read_file(slot, part, FILE_LIMIT as u32);
    let main = get(host::MAIN)?;
    let temp = get(host::TEMP)?;
    let backup = if main.is_none() {
        get(host::BACKUP)?
    } else {
        None
    };
    save::recover(
        main.as_deref(),
        temp.as_deref(),
        backup.as_deref(),
        id,
        None,
    )
}

#[derive(Default)]
pub struct Storage {
    pending: Option<Save>,
    interrupted: bool,
}

impl Storage {
    pub fn must_retry(&self) -> bool {
        self.interrupted
    }

    pub fn event(&mut self, phase: u32, slot: u32, session: &mut Session) -> Result<()> {
        let result = self.save(phase, slot, session);
        if result.is_err() {
            self.interrupted = true;
        }
        result
    }

    fn save(&mut self, phase: u32, slot: u32, session: &mut Session) -> Result<()> {
        match phase {
            host::SNAPSHOT => {
                self.pending = None;
                let Some(file) = session.pending_save()? else {
                    return Ok(());
                };
                let bytes = save::encode(&file)?;
                if !host::stage(slot, &bytes) {
                    return Err("could not stage equipment save".into());
                }
                let verify = host::read_file(slot, host::TEMP, FILE_LIMIT as u32)?
                    .ok_or("missing staged file")?;
                if save::decode(&verify, file.character_id)? != file {
                    return Err("invalid staged equipment file".into());
                }
                self.pending = Some(file);
            }
            host::COMMITTED => {
                if let Some(written) = self.pending.take() {
                    if !host::finish(slot, true) {
                        return Err("could not replace equipment file".into());
                    }
                    self.interrupted = false;
                    session.saved_successfully(&written)?;
                }
            }
            host::ABORTED => {
                if self.pending.take().is_some() && !self.interrupted && !host::finish(slot, false)
                {
                    return Err("could not discard aborted snapshot".into());
                }
            }
            host::INTERRUPTED => {
                self.interrupted |= self.pending.take().is_some();
            }
            _ => {}
        }
        Ok(())
    }
}

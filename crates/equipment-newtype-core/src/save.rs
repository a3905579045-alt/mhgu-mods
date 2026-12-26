//! A single checksummed Zstandard frame containing ordinary UTF-8 JSON.
use crate::{Result, character::Save, frame};
use alloc::{string::ToString, vec::Vec};
pub const FILE_LIMIT: usize = 2 * 1024 * 1024;
const JSON_LIMIT: usize = 8 * 1024 * 1024;
const WINDOW_LIMIT: u64 = 2 * 1024 * 1024;

pub fn encode(save: &Save) -> Result<Vec<u8>> {
    save.validate(save.character_id)?;
    let json = serde_json::to_vec(save).map_err(|e| e.to_string())?;
    if json.len() > JSON_LIMIT {
        return Err("save JSON too large".into());
    }
    let frame = frame::compress(&json);
    if frame.len() > FILE_LIMIT {
        return Err("compressed save too large".into());
    }
    Ok(frame)
}

pub fn decode(bytes: &[u8], character_id: u64) -> Result<Save> {
    if bytes.len() > FILE_LIMIT {
        return Err("compressed save too large".into());
    }
    let json = frame::decompress(bytes, WINDOW_LIMIT, JSON_LIMIT)?;
    let save: Save = serde_json::from_slice(&json).map_err(|e| e.to_string())?;
    save.validate(character_id)?;
    Ok(save)
}

/// Never turn unreadable data or an interrupted transaction into an empty hunter.
/// Automatic recovery requires proof from the owner of the shared inventory.
pub fn recover(
    main: Option<&[u8]>,
    pending: Option<&[u8]>,
    backup: Option<&[u8]>,
    character: u64,
    confirmed_generation: Option<u64>,
) -> Result<Option<Save>> {
    let current = main.map(|b| decode(b, character)).transpose()?;
    if pending.is_none() && (current.is_some() || backup.is_none()) {
        return Ok(current);
    }
    let prior = match current {
        Some(s) => Some(s),
        None => backup.map(|b| decode(b, character)).transpose()?,
    };
    let candidate = pending.map(|b| decode(b, character)).transpose()?;
    if candidate.is_some() && candidate == prior {
        return Ok(prior);
    }
    if let Some(id) = confirmed_generation {
        if candidate.as_ref().is_some_and(|s| s.generation == id) {
            return Ok(candidate);
        }
        if prior.as_ref().is_some_and(|s| s.generation == id) {
            return Ok(prior);
        }
    }
    Err("interrupted save: shared inventory not confirmed".into())
}

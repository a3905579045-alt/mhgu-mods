//! A single checksummed Zstandard frame containing ordinary UTF-8 JSON.
use crate::{Result, character::Save};
use alloc::{string::ToString, vec::Vec};
use ruzstd::{
    decoding::{BlockDecodingStrategy, FrameDecoder},
    encoding::{CompressionLevel, compress_to_vec},
};

pub const FILE_LIMIT: usize = 2 * 1024 * 1024;
const JSON_LIMIT: usize = 8 * 1024 * 1024;
const WINDOW_LIMIT: u64 = 2 * 1024 * 1024;

pub fn encode(save: &Save) -> Result<Vec<u8>> {
    save.validate(save.character_id)?;
    let json = serde_json::to_vec(save).map_err(|e| e.to_string())?;
    if json.len() > JSON_LIMIT {
        return Err("save JSON too large".into());
    }
    let frame = compress_to_vec(json.as_slice(), CompressionLevel::Fastest);
    if frame.len() > FILE_LIMIT {
        return Err("compressed save too large".into());
    }
    Ok(frame)
}

pub fn decode(mut bytes: &[u8], character_id: u64) -> Result<Save> {
    if bytes.len() > FILE_LIMIT {
        return Err("compressed save too large".into());
    }
    let mut decoder = FrameDecoder::new();
    decoder.set_max_window_size(WINDOW_LIMIT);
    decoder
        .init(&mut bytes)
        .map_err(|_| "invalid Zstd header or window")?;
    let size = decoder.content_size();
    if size > JSON_LIMIT as u64 {
        return Err("save JSON too large".into());
    }
    let mut json = Vec::with_capacity(size as usize);
    while !decoder.is_finished() {
        decoder
            .decode_blocks(&mut bytes, BlockDecodingStrategy::UptoBlocks(1))
            .map_err(|_| "invalid Zstd block")?;
        if decoder.can_collect() > JSON_LIMIT - json.len() {
            return Err("save JSON too large".into());
        }
        decoder
            .collect_to_writer(&mut json)
            .map_err(|_| "Zstd output failed")?;
    }
    if !bytes.is_empty()
        || (size != 0 && size != json.len() as u64)
        || decoder.get_checksum_from_data().is_none()
        || decoder.get_checksum_from_data() != decoder.get_calculated_checksum()
    {
        return Err("invalid frame size or checksum".into());
    }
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

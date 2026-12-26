//! A single checksummed Zstd frame. File and network budgets are independent.
use crate::Result;
use alloc::vec::Vec;
use ruzstd::{
    decoding::{BlockDecodingStrategy, FrameDecoder},
    encoding::{CompressionLevel, compress_to_vec},
};

pub(crate) fn compress(bytes: &[u8]) -> Vec<u8> {
    compress_to_vec(bytes, CompressionLevel::Fastest)
}

pub(crate) fn decompress(mut bytes: &[u8], window: u64, limit: usize) -> Result<Vec<u8>> {
    let mut decoder = FrameDecoder::new();
    decoder.set_max_window_size(window);
    decoder
        .init(&mut bytes)
        .map_err(|_| "invalid Zstd header or window")?;
    let size = decoder.content_size();
    if size > limit as u64 {
        return Err("decompressed frame too large".into());
    }
    let mut out = Vec::with_capacity(size as usize);
    while !decoder.is_finished() {
        decoder
            .decode_blocks(&mut bytes, BlockDecodingStrategy::UptoBlocks(1))
            .map_err(|_| "invalid Zstd block")?;
        if decoder.can_collect() > limit - out.len() {
            return Err("decompressed frame too large".into());
        }
        decoder
            .collect_to_writer(&mut out)
            .map_err(|_| "Zstd output failed")?;
    }
    if !bytes.is_empty()
        || (size != 0 && size != out.len() as u64)
        || decoder.get_checksum_from_data().is_none()
        || decoder.get_checksum_from_data() != decoder.get_calculated_checksum()
    {
        return Err("invalid frame size or checksum".into());
    }
    Ok(out)
}

//! GU 1.4 rPlayerPartsDisp from helm.arc.

pub const PARTS_DISP: u32 = 0x66c8_9ed2;
const TABLE_SIZE: usize = 0x1c9 + 32 * 20;

#[derive(Debug, serde::Serialize)]
pub struct Visibility {
    pub face: Vec<u32>,
    pub hair: Vec<u32>,
}

/// Visible MOD groups for face000 and hair000 without makeup.
/// An absent or unsupported table yields None. A closed helmet can hide both parts.
pub fn parse(data: &[u8], sex: &str) -> Option<Visibility> {
    // GU 1.4 XFS, 32 rows. Both default styles select row zero (0x28715c).
    if data.len() != TABLE_SIZE
        || !data.starts_with(b"XFS\0\x10\0\x01\0")
        || data[0x24..0x28] != PARTS_DISP.to_le_bytes()
        || data[0x1c5..0x1c9] != 32u32.to_le_bytes()
    {
        return None;
    }
    // Only groups present on hair000 and face000. Face bit 5 enables makeup.
    let hair_count = match sex {
        "m" => 7,
        "f" => 6,
        _ => return None,
    };
    let hair = u16::from_le_bytes([data[0x1d5], data[0x1d6]]);
    let face = u16::from_le_bytes([data[0x1db], data[0x1dc]]) >> 9;
    Some(Visibility {
        face: (0..5).filter(|i| face & (1 << i) != 0).collect(),
        hair: (0..hair_count).filter(|i| hair & (1 << i) != 0).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_groups_exclude_makeup_and_missing_hair() {
        let mut xfs = [0; TABLE_SIZE];
        xfs[..8].copy_from_slice(b"XFS\0\x10\0\x01\0");
        xfs[0x24..0x28].copy_from_slice(&PARTS_DISP.to_le_bytes());
        xfs[0x1c5] = 32;
        xfs[0x1d5..0x1d7].copy_from_slice(&0xfc47u16.to_le_bytes());
        xfs[0x1db..0x1dd].copy_from_slice(&0xe3ffu16.to_le_bytes());
        let male = parse(&xfs, "m").unwrap();
        assert_eq!(male.hair, [0, 1, 2, 6]);
        assert_eq!(male.face, [0, 4]);
        assert_eq!(parse(&xfs, "f").unwrap().hair, [0, 1, 2]);
        assert!(parse(&xfs, "").is_none());
        assert!(parse(&xfs[..TABLE_SIZE - 1], "m").is_none());
        xfs[0x1c5] = 0;
        assert!(parse(&xfs, "m").is_none());
    }

    #[test]
    #[ignore = "requires a local GU 1.4 RomFS"]
    fn local_helmets() -> anyhow::Result<()> {
        let romfs = std::env::var_os("MHGU_ROMFS")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game_resources/mhgu")
            });
        let read = |sex: &str, id: &str| -> anyhow::Result<_> {
            let path = format!("nativeNX/arc/player/com/{sex}/{id}/helm.arc");
            let bytes = std::fs::read(romfs.join(path))?;
            let table = mhgu_resource::arc::entries(&bytes)?
                .into_iter()
                .find(|e| e.kind == PARTS_DISP)
                .unwrap();
            Ok(parse(&table.unpack()?, sex))
        };
        assert_eq!(read("m", "100")?.unwrap().hair, [0]);
        assert_eq!(read("f", "100")?.unwrap().hair, [0, 1, 4, 5]);
        assert_eq!(read("m", "008")?.unwrap().face, [0, 1, 2, 3, 4]);
        let closed = read("m", "065")?.unwrap();
        assert!(closed.face.is_empty() && closed.hair.is_empty());
        assert!(read("m", "624")?.is_none());
        Ok(())
    }
}

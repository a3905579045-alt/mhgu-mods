//! Optional GU 1.4 pack labels. A missing table only disables its own family.
//! The equipment row selects the messages, while its model ID selects the ARC.

use mhgu_resource::{arc, quest::QUEST_GMD_KIND};
use std::{collections::HashMap, fs::File, io::Read, path::Path};

const LIMIT: usize = 4 * 1024 * 1024;

fn read(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= LIMIT).then_some(bytes)
}

fn word(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn messages(data: &[u8], count: usize) -> Option<Vec<String>> {
    if !data.starts_with(b"GMD\0") || word(data, 24)? != count {
        return None;
    }
    // Named GMDs have an additional label index before the same UTF-8 tail.
    let body = data.get(40..)?;
    let start = body.len().checked_sub(word(data, 32)?)?;
    let text = std::str::from_utf8(&body[start..])
        .ok()?
        .strip_suffix('\0')?;
    let fields: Vec<_> = text
        .split('\0')
        .take(count + 1)
        .map(str::to_owned)
        .collect();
    (fields.len() == count).then_some(fields)
}

fn chinese(nx: &Path, stem: &str, count: usize) -> Option<Vec<String>> {
    ["chS", "chT"].into_iter().find_map(|lang| {
        let name = format!("{lang}/{stem}_{lang}");
        if let Some(data) = read(&nx.join(format!("{name}.gmd")))
            && let Some(fields) = messages(&data, count)
        {
            return Some(fields);
        }
        let resident = read(&nx.join(format!("{lang}/arc/resident_{lang}.arc")))?;
        let key = name.replace('/', "\\");
        let entry = arc::entries(&resident)
            .ok()?
            .into_iter()
            .find(|e| e.kind == QUEST_GMD_KIND && e.name == key && e.size <= LIMIT)?;
        messages(&entry.unpack().ok()?, count)
    })
}

fn rows(
    nx: &Path,
    table: &str,
    width: usize,
    fields: usize,
    mut visit: impl FnMut(&[u8], &[String]),
) -> Option<()> {
    let data = read(&nx.join("table").join(table))?;
    let count = word(&data, 4)?;
    if !(1..=4096).contains(&count) || data.len() != 8 + count * width {
        return None;
    }
    // Only the weapon tables use a different stem for the matching GMD.
    let stem = table.split_once('.')?.0.replace("BaseData", "MsgData");
    let text = chinese(nx, &format!("table/{stem}"), count * fields)?;
    for (i, row) in data[8..].chunks_exact(width).enumerate().skip(1) {
        if word(row, 0) == Some(i) {
            visit(row, &text[i * fields..(i + 1) * fields]);
        }
    }
    Some(())
}

fn add(out: &mut HashMap<String, String>, path: String, name: &str) {
    let name = name.trim();
    if matches!(name, "" | "@" | "―") || name.len() > 256 || name.contains(['\r', '\n']) {
        return;
    }
    // Several ranks, upgrade names and color variants can share a model.
    let label = out.entry(path).or_default();
    if label.len() < 1024 && !label.split(" / ").any(|s| s == name) {
        if !label.is_empty() {
            label.push_str(" / ");
        }
        label.push_str(name);
    }
}

fn monsters(nx: &Path, out: &mut HashMap<String, String>) -> Option<()> {
    // GU 1.4 layout table 0x1597ea4, read by 0x50b64. The result archive's
    // carve tables follow this order, omitting only the seven dummy slots.
    // Keep empty real names in the zip so later species stay aligned.
    let data = read(&nx.join("loc/arc/result.arc"))?;
    let entries = arc::entries(&data).ok()?;
    let tags: Vec<_> = entries
        .iter()
        .filter(|e| e.kind == 0x33a8_4e14)
        .filter_map(|e| e.name.strip_prefix(r"enemy\hagi\hagi_s0_"))
        .collect();
    // Retail and expansion each list large, then small monsters in ID
    // order. Reject re-sorted directories instead of shifting every label.
    if tags.len() != 130 {
        return None;
    }
    for (range, prefix) in [
        (0..71, "em"),
        (71..105, "ems"),
        (105..128, "em"),
        (128..130, "ems"),
    ] {
        let group = &tags[range];
        if !group.is_sorted_by(|a, b| a < b) {
            return None;
        }
        for tag in group {
            let id = tag.strip_prefix(prefix)?.as_bytes();
            if id.len() != 6
                || id[3] != b'_'
                || !id[..3].iter().chain(&id[4..]).all(u8::is_ascii_digit)
            {
                return None;
            }
        }
    }
    let fields = chinese(nx, "GUI/06_msg/monsterName", 268)?;
    if !fields[105..112].iter().all(|s| s.starts_with("dummy")) {
        return None;
    }
    let names = fields[..105].iter().chain(&fields[112..137]);
    for (tag, name) in tags.into_iter().zip(names) {
        add(out, format!("enemy/{tag}.arc"), name);
    }
    Some(())
}

/// Keys are relative to nativeNX/arc, with forward slashes. Prefer Simplified
/// Chinese and fall back to Traditional Chinese per message file.
pub fn labels(romfs: &Path) -> HashMap<String, String> {
    let nx = romfs.join("nativeNX");
    let mut out = HashMap::new();
    rows(&nx, "armorSeriesData.asd", 127, 10, |row, text| {
        let model = u16::from_le_bytes([row[11], row[12]]);
        for (part, file) in ["helm", "body", "arm", "wst", "leg"].iter().enumerate() {
            for (sex, enabled) in [("m", row[13]), ("f", row[14])] {
                if row[6 + part] == 1 && enabled == 1 {
                    add(
                        &mut out,
                        format!("player/com/{sex}/{model:03}/{file}.arc"),
                        &text[part],
                    );
                }
            }
        }
    });
    for kind in 0..=14 {
        let width = match kind {
            5 => continue,
            4 | 6 => 32,
            8 | 9 | 11 | 13 | 14 => 34,
            _ => 33,
        };
        let table = format!("weapon{kind:02}BaseData.w{kind:02}d");
        rows(&nx, &table, width, 6, |row, text| {
            let model = u16::from_le_bytes([row[4], row[5]]);
            for name in text.iter().step_by(2) {
                add(&mut out, format!("weapon/w{kind:02}/{model:03}.arc"), name);
            }
        });
    }
    // Packed fields in serialization order (GU 0xeca68, 0xf2a44, 0xf11b4).
    rows(&nx, "insectData.isd", 47, 1, |row, text| {
        if let Some(model) = word(row, 9) {
            add(&mut out, format!("weapon/bug/{model:03}.arc"), &text[0]);
        }
    });
    rows(&nx, "otWeaponData.owp", 31, 2, |row, text| {
        let model = u16::from_le_bytes([row[4], row[5]]);
        add(&mut out, format!("otomo/mod/{model:03}/w.arc"), &text[0]);
    });
    rows(&nx, "otArmorData.oar", 33, 4, |row, text| {
        for (part, file) in ["h", "b"].iter().enumerate() {
            if row[12 + part] == 1 {
                add(
                    &mut out,
                    format!("otomo/mod/{:03}/{file}.arc", row[6]),
                    &text[part],
                );
            }
        }
    });
    monsters(&nx, &mut out);
    let arc = nx.join("arc");
    out.retain(|path, _| arc.join(path).is_file());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_names_keep_their_indices_and_invalid_lengths_fail() {
        let mut data = vec![0; 40];
        data[..4].copy_from_slice(b"GMD\0");
        data[24..28].copy_from_slice(&3u32.to_le_bytes());
        data[32..36].copy_from_slice(&5u32.to_le_bytes());
        data.extend(b"a\0\0b\0");
        assert_eq!(messages(&data, 3).unwrap(), ["a", "", "b"]);
        assert!(messages(&data, 2).is_none());
        data[32] = 6;
        assert!(messages(&data, 3).is_none());
    }

    #[test]
    fn shared_model_keeps_unique_names_in_table_order() {
        let mut out = HashMap::new();
        for name in ["甲", "乙", "甲", "@", ""] {
            add(&mut out, "model.arc".into(), name);
        }
        assert_eq!(out["model.arc"], "甲 / 乙");
    }

    #[test]
    #[ignore = "requires a local GU 1.4 RomFS with Simplified Chinese"]
    fn local_chinese_pack_names() {
        let romfs = std::env::var_os("MHGU_ROMFS")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game_resources/mhgu")
            });
        let names = labels(&romfs);
        for family in ["player/", "weapon/w", "weapon/bug/", "otomo/", "enemy/"] {
            eprintln!(
                "{family} {}",
                names.keys().filter(|key| key.starts_with(family)).count()
            );
        }
        assert_eq!(
            names["player/com/m/100/body.arc"],
            "雷狼龙轻甲 / 雷狼龙S轻甲"
        );
        assert_eq!(names["weapon/w00/001.arc"], "龙颚 / 巨颚 / 大王颚");
        assert!(names["weapon/w00/130.arc"].starts_with("贝鲁纳大剑"));
        assert_eq!(names["weapon/bug/003.arc"], "原初锹形虫");
        assert!(names["otomo/mod/132/h.arc"].starts_with("贝鲁纳猫兜帽"));
        assert_eq!(names["enemy/em057_00.arc"], "雷狼龙");
        assert_eq!(names["enemy/em057_04.arc"], "金雷公雷狼龙");
        assert!(!names.contains_key("enemy/em087_00.arc"));
        assert_eq!(names["enemy/em088_00.arc"], "阁螳螂");
        assert_eq!(names["enemy/ems022_00.arc"], "桃毛兽");
    }
}

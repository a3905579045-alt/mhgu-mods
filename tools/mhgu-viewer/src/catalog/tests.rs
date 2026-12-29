use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn pack(dir: &Path, name: &str, value: u8) -> Result<()> {
    let bytes = arc::encode(
        &[arc::MODEL, arc::MATERIAL, arc::TEXTURE].map(|kind| arc::Asset {
            kind,
            name: r"test\Shared".into(),
            data: vec![value; 500],
        }),
    )?;
    fs::write(dir.join(name), bytes)?;
    Ok(())
}

#[test]
fn stable_pack_keys_own_materials_and_loose_files() -> Result<()> {
    let base = std::env::temp_dir().join(format!(
        "mhgu-viewer-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    fs::create_dir(&base)?;
    let path = base.join("fixture");
    fs::create_dir(&path)?;
    pack(&path, "b.arc", 12)?;
    let load = || Catalog::scan(std::slice::from_ref(&path));
    let key = "fixture|b.arc|test/Shared.mod";
    assert_eq!(load()?.get(key)?.read()?, vec![12; 500]);
    pack(&path, "a.arc", 8)?;
    fs::write(path.join("Glow.EFL"), [40, 16])?;
    fs::write(path.join("other.ean"), [64])?;
    let cat = load()?;
    assert!(cat.warnings.is_empty());
    assert_eq!(cat.sources["fixture"], 5);
    assert_eq!(cat.order.len(), 5);
    assert_eq!(cat.get("fixture||Glow.efl")?.read()?, [40, 16]);
    let owner = cat.get(key)?;
    assert_eq!(
        cat.require(owner, "TEST/SHARED", "mrl")?.read()?,
        vec![12; 500]
    );
    assert_eq!(
        cat.require(owner, r"\test\shared.TEX", "tex")?.read()?,
        vec![12; 500]
    );
    assert_eq!(cat.require(owner, "other", "ean")?.read()?, [64]);
    assert!(cat.resolve(owner, "Shared", "tex").is_none());
    assert!(owner.matches(&["fixture", "b.arc", "shared"]));
    assert!(!owner.matches(&["a.arc"]));
    assert!(cat.get("../outside").is_err());
    let json = serde_json::to_string(owner)?;
    assert!(!json.contains(&base.to_string_lossy().to_string()));
    fs::write(path.join("bad.arc"), b"ARC")?;
    let refreshed = load()?;
    assert_eq!(refreshed.warnings.len(), 1);
    assert_eq!(refreshed.get(key)?.read()?, vec![12; 500]);
    let romfs = path.join("romfs");
    fs::create_dir_all(romfs.join("nativeNX/arc"))?;
    fs::create_dir_all(romfs.join("nativeNX/table/equipment"))?;
    pack(&romfs.join("nativeNX/arc"), "b.arc", 17)?;
    assert_eq!(Catalog::scan(&[romfs])?.get(key)?.read()?, vec![17; 500]);
    fs::remove_dir_all(base)?;
    Ok(())
}

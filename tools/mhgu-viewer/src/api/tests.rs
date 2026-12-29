use super::*;
use axum::body::to_bytes;
use serde_json::Value;
use std::path::Path;

async fn json_body(response: Response) -> Result<Value> {
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 32 * 1024 * 1024).await?;
    Ok(serde_json::from_slice(&body)?)
}

fn resource(asset: &Value, slot: Option<usize>) -> Resource {
    Resource {
        key: asset["key"].as_str().unwrap().to_owned(),
        slot,
    }
}

#[tokio::test]
#[ignore = "requires local GU 1.4 RomFS"]
async fn preview_scenes_link_the_actual_assets() -> Result<()> {
    let root = std::env::var_os("MHGU_ROMFS")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game_resources/mhgu"));
    let cat = Arc::new(Catalog::scan(&[root])?);
    let lib = Arc::new(Library {
        catalog: RwLock::new(cat.clone()),
        paths: vec![],
        workers: Semaphore::new(1),
    });
    let defaults = json_body(info(State(lib.clone())).await).await?;
    let model = json_body(decode(&cat, resource(&defaults["hunter"], None))?).await?;
    let parts = model["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 5);
    let helm = parts
        .iter()
        .find(|a| a["pack"].as_str().unwrap().ends_with("helm.arc"))
        .unwrap();
    let head = json_body(decode(&cat, resource(helm, None))?).await?;
    assert_eq!(head["head"][0]["groups"], json!([0, 1, 2, 3, 4]));
    assert_eq!(head["head"][1]["groups"], json!([0]));
    for binding in model["materials"].as_object().unwrap().values() {
        let tex = decode(&cat, resource(&binding["texture"], None))?;
        assert_eq!(tex.headers()[header::CONTENT_TYPE], "image/png");
    }
    let idle = json_body(decode(&cat, resource(&defaults["idle"], Some(1)))?).await?;
    assert_eq!(idle["frames"], 199);
    for key in ["spark", "flare"] {
        let fx = json_body(decode(&cat, resource(&defaults[key], None))?).await?;
        assert!(!fx["models"].as_object().unwrap().is_empty());
        assert_eq!(fx["effect"]["warnings"], json!([]));
    }
    let q = Query(Search {
        kind: "efl".into(),
        q: "player/quest/com.arc cm005_010.efl".into(),
        ..Default::default()
    });
    let result = json_body(assets(State(lib), q).await).await?;
    assert_eq!(result["total"], 1);
    let fx = json_body(decode(&cat, resource(&result["items"][0], None))?).await?;
    assert!(!fx["textures"].as_object().unwrap().is_empty());
    assert!(
        fx["effect"]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|layer| {
                layer["atlas"]["frames"]
                    .as_array()
                    .is_some_and(|frames| !frames.is_empty())
            })
    );
    Ok(())
}

#[tokio::test]
async fn local_scenes_have_searchable_titles_and_only_use_indexed_keys() -> Result<()> {
    let base = std::env::temp_dir().join(format!(
        "viewer-scene-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    let folder = base.join("scenes");
    std::fs::create_dir_all(&folder)?;
    let preset = json!({"version":1,"title":"风缠","layers":[],"cues":[[10,"发动"]]});
    std::fs::write(folder.join("wind.scene.json"), preset.to_string())?;
    std::fs::write(folder.join("private.json"), preset.to_string())?;
    std::fs::write(folder.join("invalid.scene.json"), "{}")?;
    let cat = Arc::new(Catalog::scan(&[folder])?);
    let lib = Arc::new(Library {
        catalog: RwLock::new(cat.clone()),
        paths: vec![],
        workers: Semaphore::new(1),
    });
    let listing = json_body(info(State(lib.clone())).await).await?;
    let scenes = listing["scenes"].as_array().unwrap();
    assert_eq!(scenes.len(), 1);
    assert_eq!(cat.warnings.len(), 1);
    assert_eq!(scenes[0]["key"], "scenes||wind.scene.json");
    assert_eq!(
        json_body(decode(&cat, resource(&scenes[0], None))?).await?,
        preset
    );
    let found = json_body(
        assets(
            State(lib),
            Query(Search {
                kind: "scene".into(),
                q: "风缠".into(),
                ..Default::default()
            }),
        )
        .await,
    )
    .await?;
    assert_eq!(found["items"], listing["scenes"]);
    assert!(cat.get("scenes||private.json").is_err());
    std::fs::remove_dir_all(base)?;
    Ok(())
}

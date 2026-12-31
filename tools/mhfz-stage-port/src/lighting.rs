//! Convert the selected NSO environment into an area-local GU v22 -f scheduler.
use anyhow::{Context, Result, ensure};
use glam::Vec3;
use mhfz_resource::stage::StageEnvironment;
use mhgu_resource::sdl::{Node, Scene, Value::*, Values};

const INFINITE: u32 = 0x5982_031d;
const HEMISPHERE: u32 = 0x60c1_0879;
const LIGHT_LAYER: u32 = 16;
const FILTER_LAYER: u32 = 17;

fn rgb([r, g, b]: [u8; 3]) -> [f32; 4] {
    [r, g, b, 0].map(|c| f32::from(c) / 255.)
}

fn lights(scene: &mut Scene, env: &StageEnvironment) -> Result<u32> {
    let [sun, fill, third] = &env.lights;
    // Both ruins areas have two directional lights and a zero third direction.
    // Vita 81010F58 uploads vectors towards the source, as GU 923650 expects.
    ensure!(
        third.direction == [0.; 3],
        "unsupported third directional light"
    );
    let direction = |v: [f32; 3]| {
        (-Vec3::from_array(v))
            .try_normalize()
            .map(|d| d.extend(0.).to_array())
            .context("invalid stage light direction")
    };
    let dirs = [direction(sun.direction)?, direction(fill.direction)?];
    let colors = [rgb(sun.diffuse), rgb(fill.diffuse)];
    // 81011C08 sums the ambient terms. Equal front/back values make the GU
    // hemisphere independent of the surface normal, like the source ambient.
    let mut ambient = [0.; 4];
    for light in &env.lights {
        for (out, c) in ambient.iter_mut().zip(rgb(light.ambient)) {
            *out += c;
        }
    }
    let shadow_target = scene.nodes.len() as u32;
    for (prefix, group, directional, hemisphere) in [
        ("PL", 0, 0x225f_e30d, 0x0a09_838d),
        ("EM", 1, INFINITE, HEMISPHERE),
        ("s", 4, INFINITE, HEMISPHERE),
    ] {
        for slot in 0..2 {
            let name = if group == 4 {
                format!("s{}-InfiniteLight", slot + 2)
            } else {
                format!("{prefix}0{}-InfiniteLight", slot + 1)
            };
            let id = scene.object(&name, LIGHT_LAYER, directional);
            scene.set(id, "Draw", Bool(true));
            scene.set(id, "mGroup", Uint(group));
            scene.set(id, "mColor", Vector(colors[slot]));
            scene.set(id, "mBalance", Float(0.));
            scene.set(
                id,
                "ShadowGroup0",
                Float(if slot == 0 && group != 4 { 1. } else { 0. }),
            );
            scene.set(id, "mDir", Vector(dirs[slot]));
            if group == 0 {
                scene.set(id, "mLightIndex", Byte(slot as u8));
            }
            // Mode 3 with zero balance keeps the source RGB in both GU light buffers.
            scene.set(id, "mMode", Enum(3));
        }
        if group == 4 {
            let id = scene.object("AmbientLight", LIGHT_LAYER, 0x7dcc_e7a6);
            scene.set(id, "mGroup", Uint(group));
            scene.set(id, "mColor", Vector4(ambient));
            scene.set(id, "mLightMapAtten", Float(1.));
        } else {
            let id = scene.object(
                &format!("{prefix}03-HemiSphereLight"),
                LIGHT_LAYER,
                hemisphere,
            );
            scene.set(id, "Draw", Bool(true));
            scene.set(id, "mGroup", Uint(group));
            scene.set(id, "mAttr", Uint(2));
            scene.set(id, "mPriority", Uint(0));
            scene.set(id, "mColor", Vector(ambient));
            scene.set(id, "mBalance", Float(0.));
            scene.set(id, "mRevColor", Vector(ambient));
            scene.set(id, "mDir", Vector(dirs[0]));
        }
    }

    // GU can change the player light preset independently of the area SDL.
    // Keep all three presets on the same source event.
    let id = scene.object("StageDataSet", LIGHT_LAYER, 0x115e_1349);
    for set in 1..=3 {
        for (name, value) in [
            ("inf1-Balance", Float(0.)),
            ("inf2-Balance", Float(0.)),
            ("inf1-Color", Vector(colors[0])),
            ("inf2-Color", Vector(colors[1])),
            ("hemi-Color", Vector(ambient)),
            ("hemi-RevColor", Vector(ambient)),
        ] {
            scene.set(id, &format!("light{set}-{name}"), value);
        }
    }
    Ok(shadow_target)
}

// GU's native shadow camera needs an object reference to the new PL01.
fn shadow(scene: &mut Scene, target: u32) {
    let id = scene.object("StableShadow", LIGHT_LAYER, 0x032c_e905);
    for (name, value) in [
        ("mMapSize", Uint(1024)),
        ("mShadowDepthBias", Float(2.)),
        ("mTargetLightEnable", Bool(true)),
        ("mpTargetLight", Object(target)),
        ("mShadowSlopeScaledDepthBias", Float(1.)),
        ("mShadowViewDistance", Float(10000.)),
        ("mBackforwardViewDistance", Float(6000.)),
        ("mAlphaThreshold", Float(0.05)),
        ("mShadowDistribution", Float(0.082)),
    ] {
        scene.set(id, name, value);
    }
}

fn filters(scene: &mut Scene, env: &StageEnvironment) -> Result<()> {
    let [top, top_right, bottom, bottom_right] = env.gradient_rgba;
    ensure!(
        top == top_right && bottom == bottom_right,
        "unsupported horizontal stage gradient"
    );
    let id = scene.object("MhFilter", FILTER_LAYER, 0x60a9_43fd);
    scene.set(id, "Move", Bool(true));
    scene.set(id, "Draw", Bool(true));
    // GU 697F88 indexes 16A23F8. Slot 1 is source-alpha blending,
    // matching Vita 818EEB10 -> 818FE2EA(4, 5).
    scene.set(id, "mBreandState", Uint(1));
    scene.set(id, "mLensFlare", Bool(false));
    scene.set(id, "mTopPos", Int(0));
    scene.set(id, "mBottomPos", Int(256));
    for (edge, rgba) in [("Top", top), ("Btm", bottom)] {
        let c = rgba.map(|v| f32::from(v) / 255.);
        for side in ["Front", "Back", "Near", "Far"] {
            scene.set(id, &format!("{edge} {side}"), Color(c));
        }
    }

    let id = scene.object("ColorFog", FILTER_LAYER, 0x19e8_a182);
    let [r, g, b, _] = env.fog_rgba;
    scene.set(id, "Draw", Bool(true));
    scene.set(id, "mDistanceType", Uint(1));
    // FDistanceFogLinear multiplies the clamped distance ramp by mDensity.
    scene.set(id, "mDensity", Float(1.));
    scene.set(id, "mColor", Vector(rgb([r, g, b])));
    scene.set(id, "mStart", Float(env.fog_start));
    scene.set(id, "mEnd", Float(env.fog_end));
    Ok(())
}

pub(super) fn encode(env: &StageEnvironment) -> Result<Vec<u8>> {
    let mut scene = Scene {
        hash: 0xe231_6427,
        duration: 1,
        flags: 0,
        nodes: vec![Node {
            name: "Root".into(),
            kind: 1,
            ty: 0,
            parent: 0,
            class: 0,
            times: vec![],
            values: Values::Bytes(vec![]),
        }],
    };
    let sun = lights(&mut scene, env)?;
    shadow(&mut scene, sun);
    filters(&mut scene, env)?;
    scene.encode()
}

//! The model IDs, camera composition and cue frames belong to these offline
//! shots. The workbench itself can open any local scene with the same format.
use super::*;
use serde_json::{Value, json};

pub(super) struct Study {
    pub id: &'static str,
    pub title: &'static str,
    pub make: fn(&mut Fx),
    armor: u16,
    yaw: f32,
    distance: u32,
    pub cues: &'static [(u32, &'static str)],
}

macro_rules! study {
    ($fn:ident::$id:ident, $title:literal, $armor:literal, $yaw:expr, $distance:literal, $($at:literal $label:literal),+) => {
        Study { id:stringify!($id), title:$title, make:$fn::$id, armor:$armor,
            yaw:$yaw, distance:$distance, cues:&[$(($at,$label)),*] }
    }
}

const STUDIES: &[Study] = &[
    study!(breeze::wind, "钢龙 · 风缠", 362, -0.18, 428, 9 "起风", 46 "风缠", 102 "散去"),
    study!(crystal::scales, "天廻龙 · 光鳞", 366, -0.15, 393, 12 "汇聚", 54 "储存", 91 "消耗", 98 "回复"),
    study!(aura::dragon, "天彗龙 · 龙气激活", 699, 2.87, 536, 8 "点燃", 39 "喷射", 102 "熄灭"),
    study!(crystal::shield, "矛碎 · 重盾", 675, 0.27, 435, 27 "就绪", 63 "受击", 71 "展开", 84 "裂纹", 92 "碎裂"),
    study!(counter::bubble, "天眼 · 心眼感知", 717, -1.25, 589, 6 "回避", 38 "狐火", 69 "收束", 74 "反击", 80 "引爆"),
    study!(storm::thunder, "祖龙 · 天雷", 408, -1.24, 676, 36 "引雷", 60 "命中", 62 "落雷", 72 "余电"),
    study!(breeze::tempest, "岚龙 · 天衣无缝", 521, -0.18, 447, 9 "云涌", 42 "水衣", 82 "受伤", 89 "溃散"),
    study!(storm::kirin, "麒麟 · 雷电缠身", 378, 1.05, 385, 9 "通电", 17 "传导", 24 "缠绕", 108 "消退"),
    study!(aura::fury, "激昂金狮子 · 斗气激昂", 450, -0.23, 452, 10 "爆发", 47 "斗气", 106 "消退"),
    study!(breeze::haze, "霞龙 · 霞隐", 364, -0.44, 442, 9 "残影", 21 "烟化", 47 "霞雾", 101 "消隐"),
    study!(storm::charge, "青电主 · 荷电", 716, -1.01, 305, 8 "启动", 10 "放电", 32 "右臂", 47 "左臂", 109 "余电"),
    study!(counter::cinder, "烬灭刃 · 烬灭", 680, -1.24, 470, 12 "点燃", 39 "熔纹", 59 "火星", 85 "引爆", 90 "粉尘"),
    study!(aura::rage, "鏖魔 · 暴走", 715, -0.47, 505, 14 "一层", 48 "二层", 80 "满层", 92 "喷发"),
    study!(counter::feather, "胧隐 · 隐袭", 719, -1.23, 492, 17 "蓄势", 35 "拔刀", 48 "缠羽", 65 "命中", 69 "羽刃", 78 "散羽"),
    study!(crystal::frost, "银峰 · 不动如山", 718, 0.36, 411, 12 "凝霜", 52 "站稳", 62 "结晶", 93 "裂纹", 100 "破冰"),
];

pub(super) const LIGHT: &[Study] = &[
    study!(ore::gilt, "宝缠 · 宝甲", 681, -0.41, 310, 22 "破坏", 32 "汇聚", 44 "满层"),
    study!(flurry::gust, "白疾风 · 疾风", 677, -0.36, 399, 11 "回避", 16 "掠风", 24 "残影"),
    study!(flurry::snow, "大雪主 · 飞雪", 676, -1.25, 551, 7 "踏雪", 16 "扬雪", 74 "命中", 79 "迸散"),
    study!(surge::gold, "金雷公 · 真带电", 682, 0.11, 336, 24 "解放", 26 "放电", 46 "回跳", 66 "余电"),
    study!(impact::blast, "猛爆碎龙 · 临界爆破", 444, -1.27, 511, 61 "引爆", 65 "爆燃", 70 "黏菌", 75 "余火"),
    study!(ore::hunger, "怒食恐暴龙 · 永无止境的饥饿", 398, 0.21, 310, 29 "汲取", 34 "收拢", 39 "回复"),
    study!(flashes::guard, "老山龙 · 英雄守护", 233, -0.44, 292, 31 "免伤", 34 "岩甲", 39 "碎屑"),
    study!(impact::quake, "荒钩爪 · 震颅", 683, -1.32, 502, 61 "命中", 65 "震颅", 69 "余波"),
    study!(flashes::hone, "铠裂 · 研刃", 720, -0.4, 314, 49 "纳刀", 52 "研刃", 57 "火星"),
    study!(flashes::glare, "独眼 · 百战", 679, -0.36, 165, 14 "一层", 40 "二层", 66 "三层"),
    study!(surge::chain, "电龙 · 连击的心得", 705, 0.45, 289, 33 "第五击", 35 "电光", 39 "消退"),
];

pub(super) fn studies() -> impl Iterator<Item = (&'static str, u32, &'static Study)> {
    STUDIES
        .iter()
        .map(|s| ("", 120, s))
        .chain(LIGHT.iter().map(|s| ("light/", 90, s)))
}

fn layer(id: usize, key: String) -> Value {
    json!({
        "id":id,"key":key,"visible":true,"parent":null,"bone":null,"start":0,
        "motion":null,"slot":null,"root":false,"set":false,"auxiliary":false,"hidden":[],
        "pos":[0,0,0],"rot":[0,0,0],"scale":[1,1,1],"tint":"#ffffff","opacity":1,
    })
}

fn hunter(armor: u16, frames: u32) -> Value {
    let mut body = layer(
        1,
        format!(
            "MHGU|player/com/m/{armor:03}/body.arc|player/mod/m/pl{armor:03}/m_body{armor:03}.mod"
        ),
    );
    body["set"] = json!(true);
    body["motion"] = json!("MHGU|player/quest/com.arc|player/mot/co/co_0.lmt");
    body["slot"] = json!(67);
    body["frames"] = json!(frames);
    body
}

fn enemy(layer_id: usize, id: &str, z: i32, frames: u32) -> Value {
    let prefix = format!("MHGU|enemy/{id}_00.arc|enemy/{id}/{id}_00");
    let mut target = layer(layer_id, format!("{prefix}/mod/{id}_00.mod"));
    target["motion"] = json!(format!("{prefix}/mot/{id}_00_0.lmt"));
    target["slot"] = json!(1);
    target["frames"] = json!(frames);
    target["pos"] = json!([0, 0, z]);
    target["rot"] = json!([0, 180, 0]);
    target
}

mod props;

fn shot(spec: &Study, frames: u32) -> (Vec<Value>, Value, [i32; 3]) {
    use props::{DUAL_BLADES, GREAT_SWORD, KATANA, LIGHT_BOWGUN, iron};
    let mut contact = [0; 3];
    let mut layers = vec![hunter(spec.armor, frames)];
    let mut camera = json!({"target":[0,98,0],"yaw":spec.yaw,"pitch":0.115,
        "scale":200,"floor":0,"distance":spec.distance});
    let counter = "scenes|armor/common.arc|preview/armor/counter.lmt";
    let motion = match spec.id {
        "kirin" => {
            camera["target"] = json!([0, 102, 25]);
            layers.extend(props::dual_blades());
            Some((DUAL_BLADES, 101))
        }
        "charge" => {
            camera["target"] = json!([-17, 97, 14]);
            layers.push(props::light_bowgun());
            Some((LIGHT_BOWGUN, 105))
        }
        "cinder" => {
            contact = [-6, 134, 166];
            layers.extend([props::great_sword(), enemy(3, "em014", 307, frames)]);
            camera["target"] = json!([0, 112, 87]);
            Some((GREAT_SWORD, 107))
        }
        "feather" => {
            contact = [-4, 131, 194];
            props::draw(&mut layers, frames);
            layers.push(enemy(layers.len() + 1, "em014", 332, frames));
            camera["target"] = json!([0, 110, 91]);
            Some((counter, 1))
        }
        "hone" => {
            props::sheathe(&mut layers, frames);
            camera["target"] = json!([0, 107, 0]);
            Some((KATANA, 3))
        }
        "thunder" | "blast" | "quake" => {
            contact = [0, 14, -38];
            layers.extend([iron(), enemy(3, "em014", 340, frames)]);
            let y = if spec.id == "thunder" { 163 } else { 118 };
            camera["target"] = json!([0, y, 181]);
            camera["scale"] = json!(380);
            Some((KATANA, 101))
        }
        "bubble" | "snow" => {
            contact = [0, 18, -52];
            layers.extend([iron(), enemy(3, "em030", 270, frames)]);
            camera["target"] = json!([0, 103, 144]);
            camera["scale"] = json!(270);
            Some((counter, 2))
        }
        "gust" => {
            layers.push(iron());
            camera["target"] = json!([0, 82, 10]);
            Some((KATANA, 12))
        }
        _ => None,
    };
    if let Some((path, slot)) = motion {
        layers[0]["motion"] = json!(path);
        layers[0]["slot"] = json!(slot);
    }
    match spec.id {
        "rage" => camera["target"] = json!([0, 117, -26]),
        "fury" => camera["target"] = json!([0, 110, 0]),
        "dragon" => camera["target"] = json!([0, 126, -29]),
        "haze" => camera["target"] = json!([-48, 97, 0]),
        "frost" => {
            camera["pitch"] = json!(0.39);
            camera["target"] = json!([0, 83, 0]);
        }
        "glare" => camera["target"] = json!([0, 145, 0]),
        "gilt" => camera["target"] = json!([16, 116, 12]),
        "guard" | "hunger" => camera["target"] = json!([0, 119, 7]),
        "chain" => camera["target"] = json!([12, 116, 0]),
        _ => (),
    }
    (layers, camera, contact)
}

fn attach(state: &mut Value, anchor: Anchor, actor: usize, contact: [i32; 3]) {
    state["parent"] = json!(actor);
    match anchor {
        Root => (),
        Chest | Back => state["bone"] = json!(2),
        Eye => {
            state["bone"] = json!(4);
            state["pos"] = json!([-3.35, 6.1, 11.7]);
        }
        // GU's left/right forearms run along +X/-X respectively. Both
        // effects use the same elbow-to-wrist local axis.
        LeftArm => state["bone"] = json!(7),
        RightArm => {
            state["bone"] = json!(11);
            state["rot"] = json!([0, 180, 0]);
        }
        LeftHand => state["bone"] = json!(8),
        RightHand => state["bone"] = json!(12),
        LeftFoot => state["bone"] = json!(16),
        RightFoot => state["bone"] = json!(19),
        // World-space impacts stay at contact. Target effects follow a monster.
        Impact => {
            state["parent"] = Value::Null;
            state["pos"] = json!(contact);
        }
        Target => {
            state["parent"] = json!(3);
            state["bone"] = json!(2);
            state["pos"] = json!(contact);
        }
    }
}

// Start times in a scene simulate events. Particle tracks themselves
// are local to activation, draw, sheathe or impact, never to an LMT slot.
impl Study {
    pub fn trigger(&self, anchor: Anchor) -> u32 {
        match (self.id, anchor) {
            ("feather", Impact) => 65,
            ("feather", LeftArm | RightArm) => 35,
            ("cinder", Impact) => 85,
            ("hone", _) => 49,
            ("charge", _) => 8,
            ("kirin", _) => 4,
            ("thunder", _) => 9,
            _ => 0,
        }
    }
}

pub(super) fn build(dir: &str, frames: u32, spec: &Study, fx: &Fx) -> (Value, Option<Value>) {
    let id = spec.id;
    let path = format!("scenes|armor/{dir}{id}.arc|{}", effect_path(id));
    let place = |layers: &mut Vec<Value>, actor: usize, contact| {
        let first = layers.len() + 1;
        for (slot, group) in fx.groups.iter().enumerate() {
            // PEL follows a joint's position. Direct EFL also inherits rotation.
            let mut state = layer(layers.len() + 1, format!("{path}_{slot:02}.efl"));
            if matches!(
                group.anchor,
                Chest | LeftHand | RightHand | LeftFoot | RightFoot | Target
            ) {
                state["key"] = json!(format!("{path}.pel"));
                state["slot"] = json!(slot);
            }
            attach(&mut state, group.anchor, actor, contact);
            state["label"] = json!(group.name);
            state["start"] = json!(group.start() + spec.trigger(group.anchor));
            layers.push(state);
        }
        first
    };
    let preset = |title: &str, layers: Vec<Value>, camera: Value, active: usize| {
        json!({
            "version":1,"title":title,"cues":spec.cues,"layers":layers,"active":active,
            "frame":0,"loop":true,"solo":false,"speed":"1","ambient":0.94,
            "grid":true,"bones":false,"wire":false,"camera":camera
        })
    };
    let (mut layers, camera, contact) = shot(spec, frames);
    let active = place(&mut layers, 1, contact);
    let scene = preset(spec.title, layers, camera, active);
    if !matches!(id, "feather" | "kirin" | "charge" | "cinder" | "hone") {
        return (scene, None);
    }

    // The same tracks and event times on three ready poses. Props are
    // siblings of the effects and can be removed without changing a track.
    let mut layers = Vec::new();
    let mut first = None;
    use props::{DUAL_BLADES, GREAT_SWORD, LIGHT_BOWGUN, dual_blades, great_sword, light_bowgun};
    for (x, yaw, label, motion, props) in [
        (-180, -6, "大剑", GREAT_SWORD, vec![great_sword()]),
        (0, -64, "双刀", DUAL_BLADES, Vec::from(dual_blades())),
        (180, 38, "轻弩", LIGHT_BOWGUN, vec![light_bowgun()]),
    ] {
        let parent = layers.len() + 1;
        let mut actor = hunter(spec.armor, frames);
        actor["id"] = json!(parent);
        actor["label"] = json!(label);
        actor["motion"] = json!(motion);
        actor["slot"] = json!(1);
        actor["pos"] = json!([x, 0, 0]);
        actor["rot"] = json!([0, yaw, 0]);
        layers.push(actor);
        for mut prop in props {
            prop["id"] = json!(layers.len() + 1);
            prop["parent"] = json!(parent);
            layers.push(prop);
        }
        let active = place(&mut layers, parent, [x + 78, 120, 46]);
        first.get_or_insert(active);
    }
    let camera =
        json!({"target":[10,107,0],"yaw":0,"pitch":0.10,"distance":1060,"scale":290,"floor":0});
    let compare = preset(
        &format!("{} · 武器对照", spec.title),
        layers,
        camera,
        first.unwrap(),
    );
    (scene, Some(compare))
}

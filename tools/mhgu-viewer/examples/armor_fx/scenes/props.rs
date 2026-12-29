//! Optional props and mount changes for the sample actors only.
//! The particle bank contains no reference to these models or motions.
use super::{Value, json, layer};

pub(super) const KATANA: &str = "MHGU|player/quest/w07.arc|player/mot/w07/w07.lmt";
pub(super) const GREAT_SWORD: &str = "MHGU|player/quest/w00.arc|player/mot/w00/w00.lmt";
pub(super) const DUAL_BLADES: &str = "MHGU|player/quest/w11.arc|player/mot/w11/w11.lmt";
pub(super) const LIGHT_BOWGUN: &str = "MHGU|player/quest/w06.arc|player/mot/w06/w06.lmt";

pub(super) fn dual_blades() -> [Value; 2] {
    [
        (2, "l", 8, json!([7.9, -0.7, -6]), 0),
        (3, "r", 12, json!([-7, -0.4, -6.5]), 180),
    ]
    .map(|(id, side, bone, pos, roll)| {
        let mut blade = prop(
            id,
            &format!("w11/017.arc|weapon/w11/sou017/sou_{side}017"),
            bone,
            pos,
            json!([0, 0, roll]),
        );
        blade["hidden"] = json!([20]);
        blade
    })
}

pub(super) fn light_bowgun() -> Value {
    let mut gun = prop(
        2,
        "w06/001.arc|weapon/w06/lbg001/lbg001",
        8,
        json!([8, 2, 1]),
        json!([0, 180, 0]),
    );
    gun["hidden"] = json!([1, 2]);
    gun
}

pub(super) fn iron() -> Value {
    sword(2, "026", 8, json!([10, 0, 58]), json!([0, 0, 180]))
}

pub(super) fn great_sword() -> Value {
    prop(
        2,
        "w00/003.arc|weapon/w00/two003/two003",
        8,
        json!([10, 0, 58]),
        json!([0, 0, 180]),
    )
}

fn prop(id: usize, path: &str, bone: u8, pos: Value, rot: Value) -> Value {
    let mut model = layer(id, format!("MHGU|weapon/{path}.mod"));
    model["parent"] = json!(1);
    model["bone"] = json!(bone);
    model["pos"] = pos;
    model["rot"] = rot;
    model
}

fn sword(id: usize, model: &str, bone: u8, pos: Value, rot: Value) -> Value {
    let mut blade = prop(
        id,
        &format!("w07/{model}.arc|weapon/w07/swo{model}/ken{model}"),
        bone,
        pos,
        rot,
    );
    blade["hidden"] = json!([21]);
    blade
}

fn mounted(mut blade: Value, label: &str, start: u32, end: u32) -> Value {
    blade["label"] = json!(label);
    blade["start"] = json!(start);
    blade["frames"] = json!(end - start);
    blade
}

pub(super) fn draw(layers: &mut Vec<Value>, frames: u32) {
    for (bone, start, end, pos, rot, label) in [
        (
            2,
            0,
            25,
            json!([-47, 51, -24]),
            json!([-85.574, -76.962, -143.382]),
            "胧隐太刀 · 背负",
        ),
        (
            12,
            25,
            43,
            json!([-12, 0, 4]),
            json!([-23.82141, 30.90972, 108.52588]),
            "胧隐太刀 · 提刀",
        ),
        (
            8,
            43,
            frames,
            json!([10, 0, 58]),
            json!([0, 0, -81]),
            "胧隐太刀 · 下劈",
        ),
    ] {
        let mut blade = sword(layers.len() + 1, "176", bone, pos, rot);
        blade["hidden"] = json!([1, 21]);
        layers.push(mounted(blade, label, start, end));
    }
}

// w07/3 switches from the right hand to the back at 49. The right-hand
// mount is the back mount expressed in that hand's local frame at contact.
pub(super) fn sheathe(layers: &mut Vec<Value>, frames: u32) {
    let back = |id| sword(id, "026", 2, json!([-44, 52, -22]), json!([92, -4, 46]));
    let mut case = back(2);
    case["label"] = json!("铁刀 · 刀鞘");
    case["hidden"] = json!([0]);
    let hand = sword(
        3,
        "026",
        12,
        json!([-11.393, -10.749, -0.742]),
        json!([-22.57, -30.055, -9.289]),
    );
    layers.extend([
        case,
        mounted(hand, "铁刀 · 收刀", 0, 49),
        mounted(back(4), "铁刀 · 背负", 49, frames),
    ]);
}

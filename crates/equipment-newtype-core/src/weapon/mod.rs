//! Resolve the weapon once per settled panel. Native record layout belongs to the game plugin.
pub mod bow;
pub mod bowgun;
pub mod kinsect;
pub mod melody;
pub mod offhand;
pub mod phial;
mod schema;
pub mod sharpness;
pub mod shelling;
pub mod special;

use crate::{
    Result,
    content::{Model, Table},
    feature::{Feature, FeatureTemplate},
};
use alloc::format;
pub(crate) use schema::bind_templates;
use serde_json::Value;

pub(crate) fn builtin(id: &str) -> bool {
    schema::lookup(id).is_some()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Weapon {
    pub special: special::Special,
    pub sharpness: Option<sharpness::Sharpness>,
    pub offhand: Option<offhand::Attribute>,
    pub kind: WeaponKind,
    pub parameters: Table<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum WeaponKind {
    /// No class-specific fields. Common features and registered parameters still apply.
    #[default]
    Normal,
    Shelling(shelling::Shelling),
    Phial(phial::Phial),
    Melody(melody::Melody),
    Kinsect(kinsect::Kinsect),
    Bow(bow::Bow),
    Bowgun(bowgun::Bowgun),
}

fn number<T: TryFrom<u64>>(v: &Value) -> Result<T> {
    v.as_u64()
        .and_then(|n| T::try_from(n).ok())
        .ok_or_else(|| "无效武器参数".into())
}

fn array<T: Default + Copy + TryFrom<u64>, const N: usize>(v: &Value) -> Result<[T; N]> {
    let fields = v
        .as_array()
        .filter(|a| a.len() == N)
        .ok_or("武器参数数量有误")?;
    let mut result = [T::default(); N];
    for (out, value) in result.iter_mut().zip(fields) {
        *out = number(value)?;
    }
    Ok(result)
}

fn require<'a>(features: &'a Table<Feature>, key: &str) -> Result<&'a Value> {
    features
        .get(key)
        .map(|f| &f.data)
        .ok_or_else(|| format!("缺少武器特性 {key}"))
}

// Registered weapons use their own kind namespace and may opt into melee features.
fn is_melee(kind: Option<u16>) -> bool {
    !bowgun::supports(kind) && kind != Some(17)
}

fn validate_features(
    model: Model,
    features: &Table<Feature>,
    templates: &Table<FeatureTemplate>,
) -> Result<Table<i32>> {
    let native = model.native_kind();
    let mut result = Table::new();
    for (key, feature) in features {
        if let Some(spec) = schema::lookup(key) {
            if feature.version != 1 || !(spec.supports)(native) {
                return Err(format!("武器不支持 {key}"));
            }
            continue;
        }
        let template = templates
            .get(key)
            .ok_or_else(|| format!("缺少特性模板 {key}"))?;
        let Some(owner) = template.registered_kind else {
            continue;
        };
        if !model.registered || owner != model.kind {
            return Err(format!("武器不支持 {key}"));
        }
        for (field, config) in &template.fields {
            let Some(tag) = &config.parameter else {
                continue;
            };
            let value = feature.data[field]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| format!("{key}.{field}: expected i32"))?;
            if result.insert(tag.clone(), value).is_some() || result.len() > 8 {
                return Err(format!("{key}: duplicate or excess parameter {tag}"));
            }
        }
    }
    Ok(result)
}

impl Weapon {
    pub fn bowgun(&self) -> Option<&bowgun::Bowgun> {
        match &self.kind {
            WeaponKind::Bowgun(gun) => Some(gun),
            _ => None,
        }
    }

    pub(crate) fn attack_bonus(&self, attack: i32) -> i32 {
        self.bowgun()
            .map_or(0, |gun| gun.barrel.attack_bonus(attack))
    }

    /// Resolve features whose fields and defaults have been checked by their templates.
    pub fn resolve(
        model: Model,
        features: &Table<Feature>,
        templates: &Table<FeatureTemplate>,
    ) -> Result<Self> {
        if model.row == 0
            || (model.registered && (model.kind < 16 || model.row < 256))
            || (!model.registered
                && (!(7..=21).contains(&model.kind) || model.kind == 12 || model.row > 255))
        {
            return Err("无效武器型号".into());
        }
        let native = model.native_kind();
        let parameters = validate_features(model, features, templates)?;
        let kind = match native {
            Some(11 | 13) => WeaponKind::Bowgun(bowgun::resolve(model.kind == 11, features)?),
            Some(15) => WeaponKind::Phial(phial::resolve(phial::SWITCH_AXE, features)?),
            Some(21) => WeaponKind::Phial(phial::resolve(phial::CHARGE_BLADE, features)?),
            Some(16) => WeaponKind::Shelling(shelling::resolve(features)?),
            Some(17) => WeaponKind::Bow(bow::resolve(features)?),
            Some(19) => WeaponKind::Melody(melody::resolve(features)?),
            Some(20) => WeaponKind::Kinsect(kinsect::resolve(features)?),
            _ => WeaponKind::Normal,
        };
        Ok(Self {
            special: special::resolve(native, features)?,
            sharpness: sharpness::resolve(features)?,
            offhand: offhand::resolve(features)?,
            kind,
            parameters,
        })
    }
}

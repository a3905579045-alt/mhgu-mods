//! Declarative inputs. Classic tables and inventory are never scanned by this loader.
use crate::{
    Result,
    battle::{Effect, Source},
    character::{CAPACITY, Id, Instance, Slot},
    feature::{Feature, FeatureDefinition, FeatureTemplate},
    stat::{Modifier, Operation, OperationKind, Stat, Stats, settle},
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    string::String,
    vec::Vec,
};
use serde::{Deserialize, Serialize};

pub(crate) mod base_stats;

pub type Table<T> = BTreeMap<String, T>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub kind: u16,
    pub row: u16,
    /// SDK weapon type and equipment ID, in a namespace separate from GU categories.
    #[serde(default)]
    pub registered: bool,
    /// Zero-based public variant of a dedicated weapon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<u8>,
    /// Process-local visual binding, assigned after linking. Never a save or wire ID.
    #[serde(skip)]
    pub resource: u16,
}

impl Model {
    pub(crate) fn native_kind(self) -> Option<u16> {
        (!self.registered).then_some(self.kind)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquipmentGroup {
    pub name: String,
    #[serde(default)]
    pub order: u32,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// Paths relative to nativeNX, in GU's extensionless resource namespace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelResources {
    pub archive: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offhand_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub female_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub female_chain: Option<String>,
}

impl ModelResources {
    fn valid(&self, slot: Slot, model: Model) -> bool {
        let path = |s: &str| {
            s.len() < 64
                && s.split('\\').all(|p| {
                    !p.is_empty()
                        && p.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                })
        };
        if !self.archive.starts_with("arc\\")
            || !path(&self.archive)
            || !path(&self.model)
            || [
                &self.offhand_model,
                &self.chain,
                &self.female_model,
                &self.female_chain,
            ]
            .into_iter()
            .flatten()
            .any(|s| !path(s))
        {
            return false;
        }
        if slot.is_armor() {
            return model.kind == slot as u16
                && model.row != 0
                && self.offhand_model.is_none()
                && (self.female_chain.is_none() || self.female_model.is_some());
        }
        slot == Slot::Weapon
            && self.chain.is_none()
            && self.female_model.is_none()
            && self.female_chain.is_none()
            && (self.offhand_model.is_none()
                || model.registered
                || matches!(model.kind, 8 | 10 | 14 | 16 | 17 | 18 | 21))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Equipment {
    pub slot: Slot,
    pub group: String,
    pub name: String,
    /// Optional explicit GU zenny sell price. When zero, derived from recipe cost.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sell_price: u32,
    /// One-based GU icon rarity. By default the base model supplies it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<u8>,
    #[serde(default)]
    pub model: Option<Model>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<alloc::boxed::Box<ModelResources>>,
    #[serde(default, with = "base_stats")]
    pub stats: Stats,
    /// Cumulative changes from Lv.2 onwards, for armor only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub armor_growth: Vec<Vec<Modifier>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub socket_rules: BTreeMap<u16, SocketRule>,
    #[serde(default)]
    pub features: Table<FeatureDefinition>,
    #[serde(default)]
    pub effects: Vec<Effect>,
}

impl Equipment {
    fn declares_socket(&self, id: u16) -> bool {
        self.stats.contains_key(&Stat::SocketLevel(id)) || self.socket_rules.contains_key(&id)
    }

    pub fn accepts_jewel(&self, socket: u16, level: u16, jewel: &Decoration) -> bool {
        level >= jewel.level
            && self
                .socket_rules
                .get(&socket)
                .is_none_or(|r| r.categories.is_empty() || r.categories.contains(&jewel.category))
    }

    fn bound(&self, templates: &Table<FeatureTemplate>) -> bool {
        self.features
            .iter()
            .all(|(id, f)| templates.get(id).is_some_and(|t| t.version == f.version))
    }

    pub fn can_wear_appearance(&self, other: &Self) -> bool {
        self.slot != Slot::Charm && self.same_kind(other)
    }

    pub(crate) fn same_kind(&self, other: &Self) -> bool {
        self.slot == other.slot
            && (self.slot != Slot::Weapon
                || self.model.map(|m| (m.registered, m.kind))
                    == other.model.map(|m| (m.registered, m.kind)))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SocketRule {
    pub min: u16,
    pub max: u16,
    pub categories: BTreeSet<String>,
}

impl Default for SocketRule {
    fn default() -> Self {
        Self {
            min: 1,
            max: 4,
            categories: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decoration {
    /// Optional RGB tint for the gem, both loose and fitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    #[serde(default)]
    pub name: String,
    /// GU zenny per loose jewel. Zero means that sales are disabled.
    #[serde(default)]
    pub sell_price: u32,
    pub level: u16,
    pub category: String,
    #[serde(with = "base_stats")]
    pub stats: Stats,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stack {
    #[default]
    Sum,
    Highest,
    Once,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Reward {
    pub description: String,
    pub modifiers: Vec<Modifier>,
    pub effects: Vec<Effect>,
    pub native_skills: Vec<u16>,
    pub hit_affinity: Option<HitAffinity>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HitAffinity {
    pub min_zone: u8,
    pub bonus: i16,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    #[serde(default)]
    pub name: String,
    pub cap: u16,
    #[serde(default)]
    pub stack: Stack,
    #[serde(default)]
    pub levels: BTreeMap<u16, Reward>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bonus {
    pub name: String,
    pub description: String,
    pub skills: Table<u16>,
    pub caps: Table<u16>,
    pub reward: Reward,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    #[serde(default)]
    pub name: String,
    pub members: BTreeSet<String>,
    pub bonuses: BTreeMap<u16, Bonus>,
}

impl Series {
    /// Number of thresholds reached, independent of their piece counts.
    pub fn level(&self, count: u16) -> u16 {
        self.bonuses.range(..=count).count() as u16
    }

    /// A higher tier describes the entire effect, including any skills it retains.
    pub fn active(&self, count: u16) -> Option<(u16, &Bonus)> {
        self.bonuses
            .range(..=count)
            .next_back()
            .map(|(&n, b)| (n, b))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cost {
    pub money: u32,
    pub materials: BTreeMap<u16, u32>,
}

/// An augment recipe can be shared by every item declaring the given feature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Target {
    Item(String),
    With {
        feature: String,
        #[serde(default)]
        kind: Option<u16>,
    },
}

impl Target {
    pub fn matches(&self, name: &str, def: &Equipment, modifiers: &[Modifier]) -> bool {
        match self {
            Self::Item(id) => name == id,
            Self::With { feature, kind } => {
                def.features.contains_key(feature)
                    && modifiers.iter().all(|m| match &m.stat {
                        Stat::Feature(path) => def
                            .features
                            .get(&path.feature)
                            .and_then(|f| f.get(&path.path))
                            .is_some(),
                        _ => true,
                    })
                    && kind.is_none_or(|k| def.model.is_some_and(|model| model.kind == k))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case")]
pub enum Product {
    Craft {
        equipment: String,
    },
    Decorate {
        jewel: String,
    },
    Derive {
        from: String,
        into: String,
    },
    UpgradeArmor {
        equipment: String,
        level: u16,
    },
    Augment {
        equipment: Target,
        modifiers: Vec<Modifier>,
        #[serde(default = "default_modifier_group")]
        group: String,
    },
}

fn default_modifier_group() -> String {
    "default".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub cost: Cost,
    #[serde(default)]
    pub rank: u16,
    pub product: Product,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Starter {
    pub equipped: Vec<String>,
    #[serde(default, rename = "box", skip_serializing_if = "Vec::is_empty")]
    pub stored: Vec<String>,
}

impl Starter {
    pub(crate) fn items(&self) -> impl Iterator<Item = (&str, bool)> {
        self.equipped
            .iter()
            .map(|id| (id.as_str(), true))
            .chain(self.stored.iter().map(|id| (id.as_str(), false)))
    }

    fn validate(&self, equipment: &Table<Equipment>) -> Result<()> {
        if self.equipped.len() + self.stored.len() > CAPACITY {
            return Err("starter exceeds inventory capacity".into());
        }
        let mut ids = BTreeSet::new();
        let mut slots = BTreeSet::new();
        for (id, equipped) in self.items() {
            let def = equipment
                .get(id)
                .ok_or_else(|| format!("unknown starter equipment {id}"))?;
            if !ids.insert(id) {
                return Err(format!("duplicate starter equipment {id}"));
            }
            if equipped && !slots.insert(def.slot) {
                return Err(format!("duplicate starter slot {:?} for {id}", def.slot));
            }
        }
        if !slots.contains(&Slot::Weapon) {
            return Err("starter must equip a weapon".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Catalog {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starter: Option<Starter>,
    pub groups: Table<EquipmentGroup>,
    pub equipment: Table<Equipment>,
    pub decorations: Table<Decoration>,
    pub skills: Table<Skill>,
    pub series: Table<Series>,
    pub recipes: Table<Recipe>,
    pub templates: Table<FeatureTemplate>,
    pub migrations: Table<Vec<crate::migration::Migration>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// Instance display overrides. Combat identity always comes from the definition.
    pub name: Option<String>,
    pub model: Option<String>,
    /// Resolved once per item revision, shared by fitting and the weapon pages.
    pub weapon: Option<crate::weapon::Weapon>,
    /// Already included in the displayed attack. GU applies it to raw attack itself.
    pub(crate) attack_bonus: i32,
    pub stats: Stats,
    pub features: Table<Feature>,
}

impl Panel {
    pub fn socket(&self, id: u16) -> Option<u16> {
        self.stats
            .get(&Stat::SocketLevel(id))
            .and_then(|&n| u16::try_from(n).ok())
    }
}

impl Catalog {
    /// Returns whether a feature was edited and the weapon needs resolving again.
    pub(crate) fn apply<'a>(
        &self,
        stats: &mut Stats,
        features: &mut Table<Feature>,
        modifiers: impl IntoIterator<Item = &'a Modifier>,
        optional: bool,
    ) -> Result<bool> {
        let mut applied = Vec::new();
        let mut edits = BTreeMap::new();
        for m in modifiers {
            if let Stat::Feature(key) = &m.stat {
                let Some(feature) = features.get(&key.feature) else {
                    if optional {
                        continue;
                    }
                    return Err(format!("missing feature {}", key.feature));
                };
                let template = self.template(&key.feature)?;
                let field = template
                    .writable_field(&key.path, &m.operations)
                    .map_err(|e| format!("{}: {e}", key.feature))?;
                let Some(value) = feature.get(&key.path) else {
                    if optional {
                        continue;
                    }
                    return Err(format!("missing field {:?}", key.path));
                };
                // Numeric operations stack. A literal string owns the entire field.
                let text = m.text();
                if let Some((_, _, previous)) = edits.insert(&m.stat, (key, field, text))
                    && (text.is_some() || previous.is_some())
                {
                    return Err("conflicting feature assignments".into());
                }
                if text.is_some() {
                    continue;
                }
                let n = field
                    .integer(value)
                    .ok_or("expected integer or enum field")?;
                stats.insert(m.stat.clone(), n);
            }
            applied.push(m);
        }
        if !applied.is_empty() {
            *stats = settle(stats, applied)?;
        }
        let changed = !edits.is_empty();
        for (stat, (key, field, text)) in edits {
            let value = match text {
                Some(s) => field.text(s, &key.path)?,
                None => {
                    let Some(n) = stats.remove(stat) else {
                        continue;
                    };
                    field.number(n, &key.path)?
                }
            };
            features
                .get_mut(&key.feature)
                .ok_or("missing feature")?
                .set(&key.path, value)?;
        }
        Ok(changed)
    }

    pub fn definition(&self, item: &Instance) -> Result<&Equipment> {
        self.equipment
            .get(&item.equipment)
            .ok_or_else(|| format!("缺少装备定义 {}", item.equipment))
    }

    pub fn name<'a>(&'a self, item: &'a Instance) -> &'a str {
        item.text(&Stat::Name)
            .unwrap_or_else(|| self.equipment_name(&item.equipment))
    }

    pub fn equipment_name<'a>(&'a self, key: &'a str) -> &'a str {
        self.equipment.get(key).map_or(key, |def| &def.name)
    }

    /// Sell price in GU zenny for an equipment definition. Uses explicit `sell_price`
    /// when configured, otherwise derives a fair fraction of its production cost.
    pub fn equipment_sell_price(&self, key: &str) -> u32 {
        let Some(def) = self.equipment.get(key) else {
            return 0;
        };
        if def.sell_price > 0 {
            return def.sell_price;
        }
        let mut best = 0u32;
        for recipe in self.recipes.values() {
            let value = match &recipe.product {
                Product::Craft { equipment } if equipment == key => recipe.cost.money / 4,
                Product::Derive { into, .. } if into == key => recipe.cost.money / 2,
                _ => continue,
            };
            best = best.max(value);
        }
        if best == 0 {
            50
        } else {
            ((best + 5) / 10 * 10).max(50)
        }
    }
    fn template(&self, id: &str) -> Result<&FeatureTemplate> {
        self.templates
            .get(id)
            .ok_or_else(|| format!("缺少特性模板 {id}"))
    }

    pub(crate) fn check_text_target(&self, item: &Instance, stat: &Stat) -> Result<()> {
        let definition = self.definition(item)?;
        let allowed = match stat {
            Stat::Name => true,
            Stat::Model => definition.slot != Slot::Charm && definition.model.is_some(),
            Stat::Feature(key) => {
                let template = self.template(&key.feature)?;
                template.field(&key.path)?.allows(OperationKind::SetString)
                    && definition.features.get(&key.feature).is_some_and(|f| {
                        f.version == template.version && f.get(&key.path).is_some()
                    })
            }
            _ => false,
        };
        if !allowed {
            return Err(format!("不可写入字符串字段 {stat:?}"));
        }
        Ok(())
    }

    fn validate_stats(&self, def: &Equipment, stats: &Stats, linked: bool) -> Result<()> {
        let ordinary = SocketRule::default();
        let mut has_attribute = false;
        for (stat, &n) in stats {
            match stat {
                Stat::Name | Stat::Model => return Err("display target in numeric stats".into()),
                Stat::SocketLevel(id) => {
                    let rule = def.socket_rules.get(id).unwrap_or(&ordinary);
                    if *id == 0 || !(i32::from(rule.min)..=i32::from(rule.max)).contains(&n) {
                        return Err(format!("invalid socket {id} level {n}"));
                    }
                }
                Stat::Element(_) | Stat::Ailment(_) if def.slot == Slot::Weapon => {
                    if has_attribute {
                        return Err("武器主手只能有一种属性或异常".into());
                    }
                    has_attribute = true;
                }
                Stat::Skill(id)
                    if n < 0 || id.is_empty() || (linked && !self.skills.contains_key(id)) =>
                {
                    return Err(format!("invalid skill {id}"));
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn panel(&self, item: &Instance) -> Result<Panel> {
        self.resolve_panel(item, true)
    }

    fn resolve_panel(&self, item: &Instance, linked: bool) -> Result<Panel> {
        let definition = self.definition(item)?;
        let mut features = Table::new();
        for (name, feature) in &definition.features {
            features.insert(name.clone(), feature.params());
        }
        let mut panel = Panel {
            name: None,
            model: None,
            weapon: None,
            attack_bonus: 0,
            stats: definition.stats.clone(),
            features,
        };
        if let Some(level @ 2..) = item.armor_level {
            let growth = definition
                .armor_growth
                .get(usize::from(level - 2))
                .ok_or("invalid armor level")?;
            self.apply(&mut panel.stats, &mut panel.features, growth, false)?;
        }
        let all = item.all_modifiers();
        for m in all.clone() {
            let slot = match m.stat {
                Stat::Name => &mut panel.name,
                Stat::Model => &mut panel.model,
                Stat::SocketLevel(id) if !definition.declares_socket(id) => {
                    return Err(format!("unknown socket {id}"));
                }
                _ => continue,
            };
            m.validate()?;
            let value = m.text().ok_or("expected SetString")?;
            if slot.is_some() {
                return Err(format!("duplicate assignment to {:?}", m.stat));
            }
            if m.stat == Stat::Model {
                self.check_text_target(item, &m.stat)?;
                if !self.equipment.get(value).is_some_and(|look| {
                    definition.can_wear_appearance(look)
                        && look.model.is_some_and(|model| model.resource != u16::MAX)
                }) {
                    return Err("实例模型缺失或类型不符".into());
                }
            }
            *slot = Some(value.into());
        }
        let operations = all.filter(|m| !matches!(m.stat, Stat::Name | Stat::Model));
        self.apply(&mut panel.stats, &mut panel.features, operations, false)?;
        // Evaluate every feature before applying any of their outputs.
        let mut selected = Vec::new();
        for (name, feature) in &definition.features {
            let template = self.template(name)?;
            if template.version != feature.version {
                return Err(format!("特性模板版本不符 {name}"));
            }
            feature.resolve(&panel.features[name], template, &mut selected)?;
        }
        if !selected.is_empty() {
            self.apply(&mut panel.stats, &mut panel.features, selected, false)?;
        }
        self.validate_stats(definition, &panel.stats, linked)?;
        if definition.slot == Slot::Weapon
            && let Some(model) = definition.model
        {
            let weapon = crate::weapon::Weapon::resolve(model, &panel.features, &self.templates)?;
            let raw = panel.stats.get(&Stat::Attack).copied().unwrap_or(0);
            panel.attack_bonus = weapon.attack_bonus(raw);
            panel.weapon = Some(weapon);
            let attack = raw
                .checked_add(panel.attack_bonus)
                .ok_or("攻击力超出范围")?;
            if !(0..=32767).contains(&attack)
                || !(-128..=127).contains(panel.stats.get(&Stat::Affinity).unwrap_or(&0))
                || !(0..=255).contains(panel.stats.get(&Stat::Defense).unwrap_or(&0))
            {
                return Err("武器属性超出范围".into());
            }
            if panel.attack_bonus != 0 {
                panel.stats.insert(Stat::Attack, attack);
            }
        }
        Ok(panel)
    }

    /// Use this same level and category check to filter the inlay picker.
    pub fn fits(&self, item: &Instance, panel: &Panel, id: u16, jewel: &str) -> Result<bool> {
        let jewel = self
            .decorations
            .get(jewel)
            .ok_or_else(|| format!("missing decoration {jewel}"))?;
        let equipment = self.definition(item)?;
        Ok(panel
            .socket(id)
            .is_some_and(|level| equipment.accepts_jewel(id, level, jewel)))
    }

    /// Check the entire item before editing it. A missing definition must leave
    /// its sockets intact. Only callers working on owned instances credit stock.
    pub(crate) fn detach_unfit(
        &self,
        item: &mut Instance,
        panel: &Panel,
    ) -> Result<Vec<(Id, u16, String)>> {
        let mut returned = Vec::new();
        for (&socket, jewel) in &item.sockets {
            if !self.fits(item, panel, socket, jewel)? {
                returned.push((item.id, socket, jewel.clone()));
            }
        }
        for (_, socket, _) in &returned {
            item.sockets.remove(socket);
        }
        Ok(returned)
    }

    // A selector may have no local weapons. Check the schema now, then validate
    // concrete panels when the registry binds the packs that supply them.
    fn validate_selector(&self, target: &Target, modifiers: &[Modifier]) -> Result<()> {
        let Target::With { feature, kind } = target else {
            return Err("missing equipment".into());
        };
        let owner = self.template(feature)?.registered_kind;
        if owner.is_some() && kind.is_some() && owner != *kind {
            return Err(format!("武器不支持 {feature}"));
        }
        for m in modifiers {
            m.validate()?;
            if let Stat::Feature(key) = &m.stat {
                let field = self
                    .template(&key.feature)?
                    .writable_field(&key.path, &m.operations)?;
                for op in &m.operations {
                    match op {
                        Operation::Override(n) => {
                            field.number(*n, &key.path)?;
                        }
                        Operation::SetString(s) => {
                            field.text(s, &key.path)?;
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_groups(&self) -> Result<()> {
        for (id, group) in &self.groups {
            if id.trim().is_empty() || group.name.trim().is_empty() {
                return Err(format!("invalid equipment group {id}"));
            }
        }
        let mut examples = BTreeMap::new();
        for (id, def) in &self.equipment {
            if !self.groups.contains_key(&def.group) {
                return Err(format!("{id}: missing equipment group {}", def.group));
            }
            // Armor shares a row across slots. Each tree is for a single weapon kind or charms.
            let first = examples.entry(&def.group).or_insert(def);
            if !(first.same_kind(def) || first.slot.is_armor() && def.slot.is_armor()) {
                return Err(format!("{id}: incompatible equipment group {}", def.group));
            }
        }
        Ok(())
    }

    pub fn validate(&mut self) -> Result<()> {
        self.validate_definitions(true)
    }

    /// Equipment and jewels can refer to skills declared by another pack.
    /// Resolve those references only after registration order no longer matters.
    pub(crate) fn validate_definitions(&mut self, linked: bool) -> Result<()> {
        self.validate_migrations()?;
        for (name, template) in &self.templates {
            template.check(name)?;
        }
        if let Some(starter) = &self.starter {
            starter.validate(&self.equipment)?;
        }
        self.validate_groups()?;
        for (id, def) in &mut self.equipment {
            if !def.slot.is_armor() && !def.armor_growth.is_empty() {
                return Err(format!("{id}: only armor has upgrade levels"));
            }
            if id.is_empty() || def.name.is_empty() {
                return Err("empty equipment id or name".into());
            }
            if def.rarity.is_some_and(|n| !(1..=11).contains(&n)) {
                return Err(format!("{id}: equipment rarity must be 1..=11"));
            }
            if let Some(resources) = &def.resources
                && !def
                    .model
                    .is_some_and(|model| resources.valid(def.slot, model))
            {
                return Err(format!("{id}: invalid model resources"));
            }
            if let Some(model) = def.model {
                if model.registered && def.slot != Slot::Weapon {
                    return Err(format!("{id}: invalid model slot"));
                }
                if model.variant.is_some() && !model.registered {
                    return Err(format!("{id}: variant requires a registered weapon"));
                }
            }
            for (name, feature) in &mut def.features {
                if (def.slot != Slot::Weapon || def.model.is_none()) && crate::weapon::builtin(name)
                {
                    return Err(format!("{id}: {name} requires a weapon model"));
                }
                if let Some(template) = self
                    .templates
                    .get(name)
                    .filter(|t| t.version == feature.version)
                {
                    if template.registered_kind.is_some_and(|kind| {
                        def.slot != Slot::Weapon
                            || !def
                                .model
                                .is_some_and(|model| model.registered && model.kind == kind)
                    }) {
                        return Err(format!("{id}: wrong weapon type for {name}"));
                    }
                    template
                        .validate_data(&mut feature.data, &mut |_, _| true)
                        .map_err(|e| format!("{id}.{name}: {e}"))?;
                }
            }
            for (&socket, rule) in &def.socket_rules {
                if socket == 0 || rule.min == 0 || rule.max < rule.min {
                    return Err(format!("invalid socket rule {id}"));
                }
            }
            for effect in &def.effects {
                effect.validate(&[Source::Equipment, Source::Appearance])?;
            }
            for mods in &def.armor_growth {
                for m in mods {
                    m.validate()?;
                    if let Stat::SocketLevel(key) = m.stat
                        && !def.declares_socket(key)
                    {
                        return Err(format!("unknown growth socket {key}"));
                    }
                }
            }
        }
        for (id, def) in &self.equipment {
            if !def.bound(&self.templates) {
                self.validate_stats(def, &def.stats, linked)
                    .map_err(|e| format!("{id}: {e}"))?;
                continue;
            }
            let mut item = Instance::new(1, id, def.slot);
            for index in 0..=def.armor_growth.len() {
                if def.slot.is_armor() {
                    item.armor_level =
                        Some(u16::try_from(index + 1).map_err(|_| "too many armor levels")?);
                }
                self.resolve_panel(&item, linked)
                    .map_err(|e| format!("{id}: {e}"))?;
            }
            for (name, feature) in &def.features {
                feature
                    .check_variants(name, self.template(name)?, &def.features, |choice| {
                        item.modifiers
                            .insert("validation".into(), alloc::vec![choice]);
                        self.resolve_panel(&item, linked).map(|_| ())
                    })
                    .map_err(|e| format!("{id}.{name}: {e}"))?;
            }
        }
        for (id, j) in &self.decorations {
            if j.level == 0
                || j.stats.iter().any(|(key, n)| match key {
                    Stat::SocketLevel(_) | Stat::Feature(_) | Stat::Name | Stat::Model => true,
                    Stat::Skill(skill) => {
                        skill.is_empty() || (linked && !self.skills.contains_key(skill)) || *n <= 0
                    }
                    _ => false,
                })
            {
                return Err(format!("invalid jewel {id}"));
            }
        }
        for (id, skill) in &self.skills {
            if id.is_empty() || skill.cap == 0 || skill.levels.contains_key(&0) {
                return Err(format!("invalid skill {id}"));
            }
            for reward in skill.levels.values() {
                reward.validate(Source::Skill)?;
            }
        }
        for (id, set) in &self.series {
            for (&pieces, bonus) in &set.bonuses {
                if pieces == 0
                    || pieces > 5
                    || bonus
                        .skills
                        .keys()
                        .chain(bonus.caps.keys())
                        .any(|s| s.is_empty() || (linked && !self.skills.contains_key(s)))
                {
                    return Err(format!("invalid set bonus {id}"));
                }
                bonus.reward.validate(Source::SetBonus)?;
            }
        }
        for (id, recipe) in &self.recipes {
            let invalid = || format!("invalid recipe {id}");
            if recipe
                .cost
                .materials
                .iter()
                .any(|(&i, &q)| i == 0 || q == 0)
            {
                return Err(invalid());
            }
            match &recipe.product {
                Product::Craft { equipment } => {
                    self.equipment.get(equipment).ok_or_else(invalid)?;
                }
                Product::Decorate { jewel } => {
                    self.decorations.get(jewel).ok_or_else(invalid)?;
                }
                Product::Derive { from, into } => {
                    let source = self.equipment.get(from).ok_or_else(invalid)?;
                    let target = self.equipment.get(into).ok_or_else(invalid)?;
                    if from == into || source.slot.is_armor() || !source.same_kind(target) {
                        return Err(invalid());
                    }
                }
                Product::UpgradeArmor { equipment, level } => {
                    let def = self.equipment.get(equipment).ok_or_else(invalid)?;
                    if !def.slot.is_armor()
                        || *level == 0
                        || usize::from(*level) > def.armor_growth.len()
                    {
                        return Err(invalid());
                    }
                }
                Product::Augment {
                    equipment,
                    modifiers,
                    group,
                } => {
                    if group.trim().is_empty() || group == crate::character::AFFIXES {
                        return Err(invalid());
                    }
                    let mut matched = false;
                    for (name, def) in &self.equipment {
                        if !equipment.matches(name, def, modifiers) {
                            continue;
                        }
                        matched = true;
                        if !modifiers.is_empty() && def.bound(&self.templates) {
                            let mut item = Instance::new(1, name, def.slot);
                            item.modifiers.insert(group.clone(), modifiers.clone());
                            self.resolve_panel(&item, linked)
                                .map_err(|e| format!("{id}.{name}: {e}"))?;
                        }
                    }
                    if !matched {
                        self.validate_selector(equipment, modifiers)
                            .map_err(|e| format!("{id}: {e}"))?;
                    }
                }
            }
        }
        crate::view::tree::EquipmentTree::build(self, |_| true)?;
        Ok(())
    }
}

impl Reward {
    fn validate(&self, source: Source) -> Result<()> {
        if self.native_skills.contains(&0) || self.hit_affinity.is_some_and(|a| a.min_zone == 0) {
            return Err("invalid native skill or hitzone".into());
        }
        for m in &self.modifiers {
            m.validate()?;
            if matches!(
                m.stat,
                Stat::SocketLevel(_) | Stat::Skill(_) | Stat::Name | Stat::Model
            ) {
                return Err("invalid reward target".into());
            }
        }
        for effect in &self.effects {
            effect.validate(&[source])?;
        }
        Ok(())
    }
}

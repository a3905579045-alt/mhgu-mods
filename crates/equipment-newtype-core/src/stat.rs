//! One settlement stage. The order in which sources are registered has no meaning.
use crate::Result;
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use serde::{Deserialize, Deserializer, Serialize, de::Error};

pub type Stats = BTreeMap<Stat, i32>;

macro_rules! elements {
    ($name:ident, $($variant:ident => $key:literal),+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
        pub enum $name { $(#[serde(rename = $key)] $variant),+ }
        impl $name {
            pub(crate) const NAMED: &'static [(&'static str, Self)] = &[$(($key, Self::$variant)),+];
        }
    }
}
elements!(Element, Fire=>"fire", Water=>"water", Thunder=>"thunder", Ice=>"ice", Dragon=>"dragon");
elements!(Ailment, Poison=>"poison", Paralysis=>"paralysis", Sleep=>"sleep", Blast=>"blast");

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureStatKey {
    pub feature: String,
    pub path: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stat {
    Attack,
    Defense,
    Affinity,
    Element(Element),
    Ailment(Ailment),
    Resistance(Element),
    Skill(String),
    #[serde(rename = "socket")]
    SocketLevel(u16),
    Name,
    Model,
    #[serde(untagged)]
    Feature(FeatureStatKey),
}

impl Stat {
    pub(crate) fn accepts_text(&self, value: Option<&str>) -> bool {
        match self {
            Self::Name => value.is_none_or(crate::character::valid_name),
            Self::Model => value.is_none_or(|id| !id.trim().is_empty()),
            Self::Feature(key) => key.valid(),
            _ => false,
        }
    }
}

impl FeatureStatKey {
    fn valid(&self) -> bool {
        !self.feature.is_empty() && !self.path.is_empty() && !self.path.iter().any(String::is_empty)
    }
}

/// Decimal inputs are normalized once. Persist integers so reloading cannot change rounding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Ratio(u32, u32);

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Ratio {
    pub fn new(num: u32, den: u32) -> Result<Self> {
        if den == 0 {
            return Err("zero denominator".into());
        }
        let div = gcd(num.into(), den.into()) as u32;
        Ok(Self(num / div, den / div))
    }
}
impl<'de> Deserialize<'de> for Ratio {
    fn deserialize<D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value {
            Fraction(u32, u32),
            Decimal(serde_json::Number),
        }
        let (num, den) = match Value::deserialize(d)? {
            Value::Fraction(n, d) => (n, d),
            Value::Decimal(number) => {
                let s = number.to_string();
                let digits = s.split_once('.').map_or(0, |(_, frac)| frac.len());
                let den = 10u32
                    .checked_pow(digits as u32)
                    .ok_or_else(|| D::Error::custom("ratio precision"))?;
                (s.replace('.', "").parse().map_err(D::Error::custom)?, den)
            }
        };
        Self::new(num, den).map_err(D::Error::custom)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", content = "value", deny_unknown_fields)]
pub enum Operation {
    Add(i32),
    Multiply(Ratio),
    AddAfterMul(i32),
    Override(i32),
    SetString(String),
    Remove,
}

/// A template grants operations by name, without the modifier's operand.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum OperationKind {
    Add,
    Multiply,
    AddAfterMul,
    Override,
    SetString,
    Remove,
}

impl Operation {
    pub fn kind(&self) -> OperationKind {
        match self {
            Self::Add(_) => OperationKind::Add,
            Self::Multiply(_) => OperationKind::Multiply,
            Self::AddAfterMul(_) => OperationKind::AddAfterMul,
            Self::Override(_) => OperationKind::Override,
            Self::SetString(_) => OperationKind::SetString,
            Self::Remove => OperationKind::Remove,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifier {
    pub stat: Stat,
    pub operations: Vec<Operation>,
}

impl Modifier {
    pub(crate) fn text(&self) -> Option<&str> {
        match self.operations.as_slice() {
            [Operation::SetString(value)] => Some(value),
            _ => None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(value) = self.text() {
            return self
                .stat
                .accepts_text(Some(value))
                .then_some(())
                .ok_or_else(|| format!("invalid SetString target or value: {:?}", self.stat));
        }
        if self.operations.is_empty() {
            return Err("empty modifier".into());
        }
        match &self.stat {
            Stat::Skill(id) if id.is_empty() => return Err("empty skill id".into()),
            Stat::SocketLevel(0) => return Err("invalid socket id".into()),
            Stat::Feature(key) if !key.valid() => return Err("invalid feature target".into()),
            Stat::Name | Stat::Model => return Err("expected a single SetString".into()),
            _ => {}
        }
        for operation in &self.operations {
            let kind = operation.kind();
            if kind == OperationKind::SetString {
                return Err("SetString must be the only operation".into());
            }
            let allowed = match self.stat {
                Stat::Skill(_) | Stat::SocketLevel(_) => matches!(
                    kind,
                    OperationKind::Add | OperationKind::Override | OperationKind::Remove
                ),
                Stat::Attack | Stat::Defense | Stat::Affinity | Stat::Resistance(_) => {
                    kind != OperationKind::Remove
                }
                _ => true, // Feature permissions are checked against the concrete field when binding.
            };
            if !allowed {
                return Err(format!("{kind:?} not allowed on {:?}", self.stat));
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Group {
    add: i64,
    factors: Vec<Ratio>,
    after: i64,
    terminal: Option<Option<i32>>,
}
impl Group {
    fn push(&mut self, op: &Operation) -> Result<()> {
        match op {
            Operation::Add(n) => self.add += i64::from(*n),
            Operation::Multiply(f) => self.factors.push(*f),
            Operation::AddAfterMul(n) => self.after += i64::from(*n),
            Operation::SetString(_) => return Err("expected numeric operation".into()),
            Operation::Override(_) | Operation::Remove => {
                if self.terminal.is_some() {
                    return Err("conflicting overrides/removals".into());
                }
                self.terminal = Some(if let Operation::Override(n) = op {
                    Some(*n)
                } else {
                    None
                });
            }
        }
        Ok(())
    }

    fn value(mut self, base: Option<i32>) -> Result<Option<i32>> {
        if let Some(terminal) = self.terminal {
            return Ok(terminal);
        }
        let overflow = "stat overflow";
        let mut top = i128::from(base.unwrap_or_default()) + i128::from(self.add);
        let mut bottom = 1i128;
        self.factors.sort_unstable();
        for Ratio(n, d) in self.factors {
            let a = gcd(top.unsigned_abs(), d.into()) as i128;
            let b = gcd(bottom as u128, n.into()) as i128;
            top = (top / a).checked_mul(i128::from(n) / b).ok_or(overflow)?;
            bottom = (bottom / b)
                .checked_mul(i128::from(d) / a)
                .ok_or(overflow)?;
        }
        let result = (top / bottom)
            .checked_add(i128::from(self.after))
            .ok_or(overflow)?;
        Ok(Some(i32::try_from(result).map_err(|_| overflow)?))
    }
}

pub fn settle<'a>(base: &Stats, sources: impl IntoIterator<Item = &'a Modifier>) -> Result<Stats> {
    let mut groups = BTreeMap::<&Stat, Group>::new();
    for source in sources {
        source.validate()?;
        let group = groups.entry(&source.stat).or_default();
        for op in &source.operations {
            group.push(op)?;
        }
    }
    let mut output = base.clone();
    for (stat, group) in groups {
        if let Stat::SocketLevel(id) = stat
            && !base.contains_key(stat)
            && group.terminal.is_none()
        {
            return Err(format!("第{id}孔已失效"));
        }
        if let Some(value) = group.value(base.get(stat).copied())? {
            output.insert(stat.clone(), value);
        } else {
            output.remove(stat);
        }
    }
    Ok(output)
}

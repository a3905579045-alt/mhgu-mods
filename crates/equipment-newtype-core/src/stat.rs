//! One settlement stage. The order in which sources are registered has no meaning.
use crate::Result;
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::str::FromStr;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

pub type Stats = BTreeMap<Stat, i32>;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Channel {
    Primary,
    Secondary,
}

macro_rules! elements {
    ($name:ident, $($variant:ident => $key:literal),+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
        pub enum $name { $($variant),+ }
        impl $name {
            fn key(self) -> &'static str { match self { $(Self::$variant => $key),+ } }
            fn parse(s: &str) -> Result<Self> {
                match s { $($key => Ok(Self::$variant)),+, _ => Err(format!("unknown {} {s}", stringify!($name))) }
            }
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

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Stat {
    Attack,
    Defense,
    Affinity,
    Element(Channel, Element),
    Ailment(Channel, Ailment),
    Resistance(Element),
    Skill(String),
    SocketLevel(u16),
    Feature(FeatureStatKey),
}

impl FromStr for Stat {
    type Err = String;
    fn from_str(key: &str) -> Result<Self> {
        let (group, name) = key.split_once('.').unwrap_or((key, ""));
        Ok(match (group, name) {
            ("attack", "") if key == group => Self::Attack,
            ("defense", "") if key == group => Self::Defense,
            ("affinity", "") if key == group => Self::Affinity,
            ("element", value) => Self::Element(Channel::Primary, Element::parse(value)?),
            ("secondary_element", value) => {
                Self::Element(Channel::Secondary, Element::parse(value)?)
            }
            ("ailment", value) => Self::Ailment(Channel::Primary, Ailment::parse(value)?),
            ("secondary_ailment", value) => {
                Self::Ailment(Channel::Secondary, Ailment::parse(value)?)
            }
            ("resistance", value) => Self::Resistance(Element::parse(value)?),
            ("skill", id) if !id.is_empty() => Self::Skill(id.into()),
            ("socket", id) if !id.starts_with('0') && id.bytes().all(|b| b.is_ascii_digit()) => {
                Self::SocketLevel(id.parse().map_err(|_| format!("invalid socket {id}"))?)
            }
            _ => return Err(format!("unknown stat {key}")),
        })
    }
}

impl Serialize for Stat {
    fn serialize<S: Serializer>(&self, s: S) -> core::result::Result<S::Ok, S::Error> {
        let prefix = |ch: &Channel| {
            if *ch == Channel::Primary {
                ""
            } else {
                "secondary_"
            }
        };
        match self {
            Self::Attack => s.serialize_str("attack"),
            Self::Defense => s.serialize_str("defense"),
            Self::Affinity => s.serialize_str("affinity"),
            Self::Element(ch, el) => {
                s.serialize_str(&format!("{}element.{}", prefix(ch), el.key()))
            }
            Self::Ailment(ch, ail) => {
                s.serialize_str(&format!("{}ailment.{}", prefix(ch), ail.key()))
            }
            Self::Resistance(el) => s.serialize_str(&format!("resistance.{}", el.key())),
            Self::Skill(id) => s.serialize_str(&format!("skill.{id}")),
            Self::SocketLevel(id) => s.serialize_str(&format!("socket.{id}")),
            Self::Feature(field) => field.serialize(s),
        }
    }
}
impl<'de> Deserialize<'de> for Stat {
    fn deserialize<D: Deserializer<'de>>(d: D) -> core::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Key {
            Name(String),
            Field(FeatureStatKey),
        }
        match Key::deserialize(d)? {
            Key::Name(name) => name.parse().map_err(D::Error::custom),
            Key::Field(field)
                if !field.feature.is_empty()
                    && !field.path.is_empty()
                    && field.path.iter().all(|name| !name.is_empty()) =>
            {
                Ok(Self::Feature(field))
            }
            _ => Err(D::Error::custom("invalid feature target")),
        }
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", content = "value", deny_unknown_fields)]
pub enum Operation {
    Add(i32),
    Multiply(Ratio),
    AddAfterMul(i32),
    Override(i32),
    Remove,
}
impl Operation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Add(_) => "Add",
            Self::Multiply(_) => "Multiply",
            Self::AddAfterMul(_) => "AddAfterMul",
            Self::Override(_) => "Override",
            Self::Remove => "Remove",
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
    pub fn validate(&self) -> Result<()> {
        if self.operations.is_empty() {
            return Err("empty modifier".into());
        }
        for op in &self.operations {
            let allowed = match self.stat {
                Stat::Skill(_) | Stat::SocketLevel(_) => matches!(
                    op,
                    Operation::Add(_) | Operation::Override(_) | Operation::Remove
                ),
                Stat::Attack | Stat::Defense | Stat::Affinity | Stat::Resistance(_) => {
                    *op != Operation::Remove
                }
                _ => true, // Feature permissions are checked against the concrete field when binding.
            };
            if !allowed {
                return Err(format!("{} not allowed on {:?}", op.name(), self.stat));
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
    fn push(&mut self, op: Operation) -> Result<()> {
        match op {
            Operation::Add(n) => self.add += i64::from(n),
            Operation::Multiply(f) => self.factors.push(f),
            Operation::AddAfterMul(n) => self.after += i64::from(n),
            Operation::Override(_) | Operation::Remove => {
                if self.terminal.is_some() {
                    return Err("conflicting overrides/removals".into());
                }
                self.terminal = Some(if let Operation::Override(n) = op {
                    Some(n)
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
        for &op in &source.operations {
            group.push(op)?;
        }
    }
    let mut output = base.clone();
    for (stat, group) in groups {
        if matches!(stat, Stat::SocketLevel(_))
            && !base.contains_key(stat)
            && group.terminal.is_none()
        {
            return Err(format!("missing socket {stat:?}"));
        }
        if let Some(value) = group.value(base.get(stat).copied())? {
            output.insert(stat.clone(), value);
        } else {
            output.remove(stat);
        }
    }
    Ok(output)
}

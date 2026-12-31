//! Feature registration and immutable, item-scoped inputs for cross-NRO callbacks.
use alloc::{collections::BTreeMap, ffi::CString, format, string::String, vec::Vec};
use equipment_newtype_api::{
    feature::{self, Craft, Hook, Output, Query, Text, ui},
    panel::{self, Draw},
};
use equipment_newtype_core::{
    Result,
    character::{Id, Instance, Slot},
    content::{Catalog, Equipment, Panel, Table},
    feature::Feature,
    session::Command,
    stat::{FeatureStatKey, Stat},
};
use serde_json::Value;

pub struct Drawing {
    pub positions: u32,
    pub title: String,
    pub draw: Draw,
}

#[derive(Clone)]
pub struct Action {
    pub item: Id,
    feature: String,
    id: u32,
}

struct Handler {
    label: &'static str,
    render: ui::Render,
    location: Location,
}

enum Location {
    Menu,
    Augment(Option<Stat>),
}

#[derive(Default)]
struct Extension {
    drawing: Option<Drawing>,
    craft: Option<Craft>,
    actions: BTreeMap<u32, Handler>,
}

#[derive(Default)]
pub struct Extensions(Table<Extension>);

fn valid_key(key: &str) -> bool {
    key.split_once(':')
        .is_some_and(|(namespace, name)| !namespace.is_empty() && !name.is_empty())
}

impl Extensions {
    pub fn register(&mut self, key: &str, hooks: &[Hook]) -> bool {
        if hooks.is_empty() || !valid_key(key) {
            return false;
        }
        // Stage only the new callbacks. A conflict rejects the whole batch.
        let current = self.0.get(key);
        let mut craft = current.and_then(|ext| ext.craft);
        let mut actions = BTreeMap::new();
        for hook in hooks {
            let (id, label, render, location) = match *hook {
                Hook::Crafted(f) if craft.is_none() => {
                    craft = Some(f);
                    continue;
                }
                Hook::Crafted(_) => return false,
                Hook::Action { id, label, render } => (id, label, render, Location::Menu),
                Hook::Augment { id, label, binding } => {
                    let value = match binding.value.get() {
                        Some("") => None,
                        Some(field) if let Some(value) = stat(key, field) => Some(value),
                        _ => return false,
                    };
                    (id, label, binding.render, Location::Augment(value))
                }
            };
            let Some(label) = label.get().filter(|s| !s.trim().is_empty()) else {
                return false;
            };
            let handler = Handler {
                label,
                render,
                location,
            };
            if id == 0
                || current.is_some_and(|ext| ext.actions.contains_key(&id))
                || actions.insert(id, handler).is_some()
            {
                return false;
            }
        }
        let ext = self.0.entry(key.into()).or_default();
        ext.craft = craft;
        ext.actions.append(&mut actions);
        true
    }

    pub fn register_panel(&mut self, key: &str, positions: u32, title: &str, draw: Draw) -> bool {
        if !valid_key(key)
            || positions == 0
            || positions & !(panel::SUMMARY | panel::PAGE) != 0
            || positions & panel::PAGE != 0 && title.trim().is_empty()
        {
            return false;
        }
        let ext = self.0.entry(key.into()).or_default();
        if ext.drawing.is_some() {
            return false;
        }
        ext.drawing = Some(Drawing {
            positions,
            title: title.into(),
            draw,
        });
        true
    }

    pub fn panels<'a>(
        &'a self,
        features: &'a Table<Feature>,
        position: u32,
    ) -> impl Iterator<Item = (&'a Drawing, &'a Feature)> {
        self.0.iter().filter_map(move |(key, p)| {
            let drawing = p.drawing.as_ref()?;
            (drawing.positions & position != 0).then_some((drawing, features.get(key)?))
        })
    }

    fn active<'a>(&'a self, def: &'a Equipment) -> impl Iterator<Item = (&'a str, &'a Extension)> {
        def.features
            .keys()
            .filter_map(|key| Some((key.as_str(), self.0.get(key)?)))
    }

    fn handlers<'a>(
        &'a self,
        def: &'a Equipment,
    ) -> impl Iterator<Item = (&'a str, u32, &'a Handler)> {
        self.active(def).flat_map(|(feature, ext)| {
            ext.actions
                .iter()
                .map(move |(&id, handler)| (feature, id, handler))
        })
    }

    pub fn actions<'a>(
        &'a self,
        def: &'a Equipment,
        item: Id,
    ) -> impl Iterator<Item = (&'static str, Action)> + 'a {
        self.handlers(def)
            .filter(|(_, _, handler)| matches!(handler.location, Location::Menu))
            .map(move |(feature, id, handler)| {
                let action = Action {
                    item,
                    feature: feature.into(),
                    id,
                };
                (handler.label, action)
            })
    }

    pub fn has_augments(&self, def: &Equipment) -> bool {
        self.handlers(def)
            .any(|(_, _, entry)| matches!(entry.location, Location::Augment(_)))
    }

    pub fn augments<'a>(
        &'a self,
        def: &'a Equipment,
        item: &'a Instance,
        panel: &'a Panel,
    ) -> impl Iterator<Item = (&'static str, &'a str, Action)> + 'a {
        self.handlers(def)
            .filter_map(move |(feature, id, handler)| {
                let Location::Augment(field) = &handler.location else {
                    return None;
                };
                let value = match field {
                    Some(Stat::Name) => item.text(&Stat::Name).unwrap_or(&def.name),
                    Some(Stat::Model) => item.text(&Stat::Model).unwrap_or(&item.equipment),
                    Some(Stat::Feature(key)) => panel
                        .features
                        .get(&key.feature)
                        .and_then(|params| params.get(&key.path))
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    _ => "",
                };
                let action = Action {
                    item: item.id,
                    feature: feature.into(),
                    id,
                };
                Some((handler.label, value, action))
            })
    }

    pub fn open(&self, catalog: &Catalog, item: &Instance, action: Action) -> Result<Page> {
        let def = catalog.definition(item)?;
        let handler = self
            .0
            .get(&action.feature)
            .filter(|_| item.id == action.item && def.features.contains_key(&action.feature))
            .and_then(|ext| ext.actions.get(&action.id))
            .ok_or("操作已失效")?;
        let panel = catalog.panel(item)?;
        let values = values(
            def,
            item,
            &action.feature,
            panel.features.get(&action.feature),
        );
        Ok(Page {
            action,
            render: handler.render,
            values,
        })
    }

    pub fn on_craft(&self, catalog: &Catalog, item: &mut Instance) {
        let Ok(base) = catalog.definition(item) else {
            return;
        };
        let mut handlers = self
            .active(base)
            .filter_map(|(k, e)| Some((k, e.craft?)))
            .peekable();
        if handlers.peek().is_none() {
            return;
        }
        let models = compatible_models(catalog, base);
        let mut next = item.clone();
        for (owner, craft) in handlers {
            let fields = values(base, item, owner, None);
            let mut valid = true;
            feature::dispatch(
                item.id,
                |query| read(&fields, &models, query),
                |out| {
                    if let Output::Write(key, value) = out
                        && let Some((group, stat)) = target(owner, key)
                    {
                        valid &= next.set_text(&group, stat, value.get().map(String::from));
                    } else {
                        valid = false;
                    }
                },
                |model, out| craft(model, out),
            );
            if !valid {
                return;
            }
        }
        // Payment already succeeded. Invalid output leaves the valid base item intact.
        if catalog.panel(&next).is_ok() {
            *item = next;
        }
    }
}

fn compatible_models<'a>(catalog: &'a Catalog, base: &Equipment) -> Vec<&'a str> {
    if base.slot != Slot::Weapon {
        return Vec::new();
    }
    let mut models = BTreeMap::new();
    for (key, def) in &catalog.equipment {
        if !base.can_wear_appearance(def) {
            continue;
        }
        let Some(model) = def.model else { continue };
        if model.resource == u16::MAX {
            continue;
        }
        #[cfg(all(target_arch = "arm", target_endian = "little"))]
        if model.registered && crate::game::registered_slots(model).is_none() {
            continue;
        }
        // Multiple upgrade nodes can share the same visible model.
        models
            .entry((model.row, model.resource))
            .or_insert(key.as_str());
    }
    models.into_values().collect()
}

fn stat(feature: &str, key: &str) -> Option<Stat> {
    Some(match key {
        "name" => Stat::Name,
        "model" => Stat::Model,
        _ => {
            let path = key.strip_prefix("feature.")?;
            if path.split('.').any(str::is_empty) {
                return None;
            }
            Stat::Feature(FeatureStatKey {
                feature: feature.into(),
                path: path.split('.').map(String::from).collect(),
            })
        }
    })
}

// Direct edits and crafting must target the same modifier group.
fn target(owner: &str, key: Text<'_>) -> Option<(String, Stat)> {
    let key = key.get()?;
    let stat = stat(owner, key)?;
    Some((format!("{owner}.{key}"), stat))
}

// Keep only the owner's string leaves. No live inventory, catalog or game pointer
// is accessible from a render callback.
fn values(
    def: &Equipment,
    item: &Instance,
    owner: &str,
    resolved: Option<&Feature>,
) -> Table<String> {
    fn collect(dst: &mut Table<String>, prefix: &str, node: &Value) {
        match node {
            Value::Object(map) => {
                for (key, v) in map {
                    collect(dst, &format!("{prefix}.{key}"), v)
                }
            }
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    collect(dst, &format!("{prefix}.{i}"), v)
                }
            }
            Value::String(s) => {
                dst.insert(prefix.into(), s.clone());
            }
            _ => {}
        }
    }
    let mut values = Table::new();
    for (key, stat, base) in [
        ("name", Stat::Name, Some(&def.name)),
        ("model", Stat::Model, def.model.map(|_| &item.equipment)),
    ] {
        if let Some(base) = base {
            values.insert(format!("base.{key}"), base.clone());
            values.insert(key.into(), item.text(&stat).unwrap_or(base).into());
        }
    }
    let defaults = &def.features[owner].data;
    collect(&mut values, "base.feature", defaults);
    collect(
        &mut values,
        "feature",
        resolved.map_or(defaults, |f| &f.data),
    );
    values
}

fn read<'a>(fields: &'a Table<String>, models: &[&'a str], query: Query<'_>) -> Option<&'a str> {
    match query {
        Query::Get(key) => fields.get(key.get()?).map(String::as_str),
        Query::Option(key, index) if key.get() == Some("model") => {
            models.get(index as usize).copied()
        }
        _ => None,
    }
}

pub struct Page {
    action: Action,
    render: ui::Render,
    values: Table<String>,
}

pub enum Response {
    Close,
    Keyboard(CString, String, u16),
    Commit(Command),
}

impl Page {
    /// # Safety
    /// Must run in Forge's ImGui frame. Returning a request never edits an item.
    pub unsafe fn draw(
        &self,
        id: u64,
        confirm: bool,
        alternate: bool,
        input: Option<&str>,
    ) -> Option<Result<Response>> {
        let mut result = None;
        let frame = ui::Frame::new(id, confirm, alternate, input);
        feature::dispatch(
            self.action.item,
            |q| read(&self.values, &[], q),
            |out| {
                result = Some(if result.is_some() {
                    Err("操作返回多个结果".into())
                } else {
                    self.response(out)
                });
            },
            |model, out| (self.render)(model, &frame, out),
        );
        result
    }

    fn response(&self, out: Output<'_>) -> Result<Response> {
        Ok(match out {
            Output::Close => Response::Close,
            Output::Keyboard(title, initial, limit) => {
                let title =
                    CString::new(title.get().ok_or("输入标题无效")?).map_err(|_| "输入标题无效")?;
                let initial = initial.get().ok_or("输入内容无效")?;
                if !(1..=26).contains(&limit)
                    || initial.encode_utf16().count() > usize::from(limit)
                    || initial.chars().any(char::is_control)
                {
                    return Err("输入内容无效".into());
                }
                Response::Keyboard(title, initial.into(), limit)
            }
            Output::Write(key, value) => {
                let (group, stat) = target(&self.action.feature, key).ok_or("无效属性键")?;
                Response::Commit(Command::SetString {
                    item: self.action.item,
                    group,
                    stat,
                    value: value.get().map(String::from),
                })
            }
        })
    }
}

#[cfg(test)]
mod tests;

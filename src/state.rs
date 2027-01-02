use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn object() -> V {
    json!({})
}
pub fn nonempty(v: &V, key: &str) -> Result<String> {
    v[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("缺少字段 {key}").into())
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Fact {
    pub text: String,
    pub kind: String,
    pub known: Vec<String>,
    #[serde(default)]
    pub people: Vec<String>,
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub importance: u8,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub locked: bool,
}
impl Fact {
    pub fn visible(&self, actor: &str) -> bool {
        !self.disabled && self.known.iter().any(|x| x == "*" || x == actor)
    }
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Delta {
    pub facts: BTreeMap<String, Fact>,
    pub memories: Vec<Fact>,
}
impl Delta {
    pub fn validate(&self, managed: &[String]) -> Result<()> {
        if self.facts.len() + self.memories.len() > 256
            || self
                .facts
                .keys()
                .any(|k| k.is_empty() || k.len() > 256 || managed.iter().any(|f| f == k))
        {
            return Err("推演包含无效字段或脚本管理的字段".into());
        }
        for f in self.facts.values().chain(&self.memories) {
            if f.text.trim().is_empty()
                || f.text.len() > 8192
                || f.kind.is_empty()
                || f.known.iter().any(|s| s.trim().is_empty())
                || f.importance > 10
            {
                return Err("无效记忆或世界事实".into());
            }
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Turn {
    pub id: String,
    pub role: String,
    pub choices: Vec<String>,
    pub selected: usize,
    pub hidden: bool,
    pub bookmark: bool,
    pub delta: Option<Delta>,
    pub skipped: bool,
    pub patch: V,
    pub hits: Vec<String>,
    #[serde(default)]
    pub correction: Option<Delta>,
    #[serde(default)]
    pub script: V,
}
impl Turn {
    pub fn new(role: &str, text: String) -> Self {
        Self {
            id: uid(),
            role: role.to_owned(),
            choices: vec![text],
            selected: 0,
            hidden: false,
            bookmark: false,
            delta: None,
            skipped: false,
            patch: V::Null,
            hits: vec![],
            correction: None,
            script: V::Null,
        }
    }
    pub fn text(&self) -> &str {
        &self.choices[self.selected]
    }
    pub fn spoken(&self) -> String {
        if self.role == "assistant" {
            extract_patch(self.text())
                .map(|p| p.0)
                .unwrap_or_else(|_| self.text().into())
        } else {
            self.text().into()
        }
    }
    pub fn pending(&self) -> bool {
        self.role == "assistant" && !self.hidden && !self.skipped && self.delta.is_none()
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Save {
    pub id: String,
    pub name: String,
    pub revision: i64,
    pub card: String,
    pub persona: String,
    pub preset: String,
    pub book: String,
    pub favorite: bool,
    pub turns: Vec<Turn>,
    pub initial: Delta,
    pub variables: V,
    pub managed: Vec<String>,
    #[serde(default = "object", skip_serializing_if = "empty_config")]
    pub compat: V,
}
#[derive(Clone, Serialize, Debug)]
pub struct World {
    pub facts: BTreeMap<String, (String, Fact)>,
    pub memories: Vec<(String, Fact)>,
    pub variables: V,
}
impl World {
    fn merge(&mut self, id: &str, d: &Delta, manual: bool) {
        for (key, f) in &d.facts {
            if manual || !self.facts.get(key).is_some_and(|(_, old)| old.locked) {
                self.facts.insert(key.clone(), (id.into(), f.clone()));
            }
        }
        self.memories
            .extend(d.memories.iter().map(|f| (id.into(), f.clone())));
    }
}
pub fn patch_variables(vars: &mut V, patch: &V) -> Result<()> {
    if patch.is_null() {
        return Ok(());
    }
    let ops = patch.as_array().ok_or("需要 JSON Patch 数组")?;
    if ops.len() > 128
        || ops.iter().any(|x| {
            !matches!(
                x["op"].as_str(),
                Some("add" | "remove" | "replace" | "test" | "move" | "copy")
            ) || x["path"].as_str().is_none_or(|s| !s.starts_with('/'))
        })
    {
        return Err("无效的变量操作".into());
    }
    let mut next = vars.clone();
    for op in ops {
        let p: json_patch::Patch = serde_json::from_value(json!([op]))?;
        json_patch::patch(&mut next, &p)?;
        if !next.is_object() || serde_json::to_vec(&next)?.len() > 262144 {
            return Err("变量超过限制".into());
        }
    }
    *vars = next;
    Ok(())
}
pub fn extract_patch(text: &str) -> Result<(String, V)> {
    let mut visible = String::new();
    let mut rest = text;
    let mut patches = Vec::new();
    let mut found = false;
    while let Some((body, tail)) = rest.split_once("<UpdateVariable>") {
        found = true;
        visible.push_str(body);
        let (raw, end) = tail
            .split_once("</UpdateVariable>")
            .ok_or("变量标签未闭合")?;
        let raw = if let Some((_, p)) = raw.split_once("<JSONPatch>") {
            p.split_once("</JSONPatch>").ok_or("JSONPatch 未闭合")?.0
        } else {
            raw
        };
        patches.extend(serde_json::from_str::<Vec<V>>(raw.trim())?);
        if patches.len() > 128 {
            return Err("单条消息的变量操作超过限制".into());
        }
        rest = end;
    }
    visible.push_str(rest);
    Ok((visible, if found { V::Array(patches) } else { V::Null }))
}
fn empty_config(v: &V) -> bool {
    v.as_object().is_some_and(|o| o.is_empty())
}
impl Save {
    pub fn new(a: &V, data: &V) -> Result<Self> {
        let mut turns = vec![];
        let mut greetings = vec![s(data, "first_mes").to_owned()];
        greetings.extend(
            arr(&data["alternate_greetings"])
                .iter()
                .filter_map(|v| v.as_str().map(String::from)),
        );
        greetings.retain(|x| !x.trim().is_empty());
        if !greetings.is_empty() {
            let mut t = Turn::new("assistant", greetings[0].clone());
            t.choices = greetings;
            t.selected = a["greeting"].as_u64().unwrap_or(0) as usize;
            if t.selected >= t.choices.len() {
                return Err("开场白索引无效".into());
            }
            t.patch = extract_patch(t.text())?.1;
            t.skipped = true;
            turns.push(t);
        }
        let ext = &data["extensions"]["native_tavern"];
        let save = Self {
            id: uid(),
            name: a["name"].as_str().unwrap_or(s(data, "name")).into(),
            revision: 0,
            card: nonempty(a, "card")?,
            persona: s(a, "persona").into(),
            preset: s(a, "preset").into(),
            book: s(a, "book").into(),
            favorite: false,
            turns,
            initial: if ext["initial"].is_null() {
                Delta::default()
            } else {
                serde_json::from_value(ext["initial"].clone())?
            },
            variables: ext["variables"]
                .as_object()
                .cloned()
                .map(V::Object)
                .unwrap_or_else(object),
            compat: a["compat"]
                .as_object()
                .cloned()
                .map(V::Object)
                .unwrap_or_else(object),
            managed: serde_json::from_value(
                ext["managed"]
                    .as_array()
                    .cloned()
                    .map(V::Array)
                    .unwrap_or(json!([])),
            )?,
        };
        save.validate()?;
        Ok(save)
    }
    pub fn validate(&self) -> Result<()> {
        if self.id.is_empty()
            || self.name.trim().is_empty()
            || !self.variables.is_object()
            || serde_json::to_vec(&self.variables)?.len() > 262144
        {
            return Err("存档无效".into());
        }
        self.initial.validate(&[])?;
        let mut ids = BTreeSet::new();
        for t in &self.turns {
            if !ids.insert(&t.id)
                || t.id.is_empty()
                || t.selected >= t.choices.len()
                || !matches!(t.role.as_str(), "user" | "assistant")
            {
                return Err("消息无效".into());
            }
            if let Some(d) = &t.delta {
                d.validate(&self.managed)?
            }
            if let Some(d) = &t.correction {
                d.validate(&[])?
            }
        }
        self.world()?;
        Ok(())
    }
    pub fn world(&self) -> Result<World> {
        let mut w = World {
            facts: BTreeMap::new(),
            memories: vec![],
            variables: self.variables.clone(),
        };
        w.merge("initial", &self.initial, true);
        for t in self.turns.iter().filter(|t| !t.hidden) {
            patch_variables(&mut w.variables, &t.patch)?;
            if let Some(d) = &t.delta {
                w.merge(&t.id, d, false)
            }
            if let Some(d) = &t.correction {
                w.merge(&t.id, d, true)
            }
            patch_variables(&mut w.variables, &t.script)?;
        }
        Ok(w)
    }
    pub fn pending(&self) -> Option<usize> {
        self.turns.iter().position(Turn::pending)
    }
    pub fn position(&self, a: &V) -> Result<usize> {
        self.turns
            .iter()
            .position(|t| t.id == s(a, "turn"))
            .ok_or("找不到消息".into())
    }
    pub fn fork(&self, i: usize) -> Self {
        let mut b = self.clone();
        b.id = uid();
        b.revision = 0;
        b.name.push_str(" · 分支");
        b.turns.truncate(i + 1);
        b
    }
    pub fn invalidate(&mut self, from: usize) {
        for t in self.turns.iter_mut().skip(from) {
            t.delta = None;
            t.skipped = false;
            t.hits.clear();
            t.correction = None;
            t.script = V::Null;
            t.patch = V::Null;
        }
    }
    pub fn modify(&mut self, a: &V) -> Result<()> {
        let action = s(a, "action");
        match action {
            "favorite" => self.favorite = !self.favorite,
            "configure" => {
                if a["compat"].is_object() {
                    self.compat = a["compat"].clone();
                }
                for (key, field) in [
                    ("name", &mut self.name),
                    ("persona", &mut self.persona),
                    ("book", &mut self.book),
                    ("preset", &mut self.preset),
                ] {
                    if let Some(x) = a[key].as_str() {
                        *field = x.into()
                    }
                }
            }
            "skip" => {
                let i = self.pending().ok_or("没有待推演消息")?;
                let t = &mut self.turns[i];
                t.patch = extract_patch(t.text())?.1;
                t.skipped = true;
            }
            "correct" => {
                let i = self.position(a)?;
                self.turns[i].correction = Some(serde_json::from_value(a["value"].clone())?);
                self.invalidate(i + 1);
            }
            "memory" => {
                let i = self.position(a)?;
                let index = a["index"].as_u64().ok_or("缺少记忆索引")? as usize;
                let m = self.turns[i]
                    .delta
                    .as_mut()
                    .and_then(|d| d.memories.get_mut(index))
                    .ok_or("找不到记忆")?;
                *m = serde_json::from_value(a["value"].clone())?;
                self.invalidate(i + 1);
            }
            "script" => {
                if self.pending().is_some() {
                    return Err("请先完成推演".into());
                }
                let t = self
                    .turns
                    .iter_mut()
                    .rev()
                    .find(|t| !t.hidden)
                    .ok_or("需要有效消息")?;
                let mut ops = arr(&t.script).to_vec();
                ops.extend_from_slice(a["patch"].as_array().ok_or("需要操作数组")?);
                t.script = V::Array(ops);
            }
            "delete" | "hide" | "bookmark" | "edit" | "select" => {
                let mut indices = vec![self.position(a)?];
                for id in arr(&a["batch"]) {
                    if let Some(i) = self
                        .turns
                        .iter()
                        .position(|t| Some(t.id.as_str()) == id.as_str())
                    {
                        indices.push(i)
                    }
                }
                indices.sort_unstable();
                indices.dedup();
                let first = indices[0];
                for i in indices.into_iter().rev() {
                    if action == "delete" {
                        self.turns.remove(i);
                        continue;
                    }
                    let t = &mut self.turns[i];
                    match action {
                        "hide" => t.hidden = !t.hidden,
                        "bookmark" => t.bookmark = !t.bookmark,
                        "edit" => t.choices[t.selected] = nonempty(a, "text")?,
                        "select" => {
                            t.selected = a["index"].as_u64().ok_or("缺少候选索引")? as usize
                        }
                        _ => unreachable!(),
                    }
                }
                if action != "bookmark" {
                    self.invalidate(first)
                }
            }
            _ => return Err("未知操作".into()),
        }
        self.validate()
    }
}

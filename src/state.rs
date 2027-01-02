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
    // v0.2 stored one patch/script pair for the then-selected candidate.
    // Pin it on the first switch without rewriting existing story events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_variant: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub writes: Vec<variables::Batch>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: BTreeMap<usize, String>,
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
            legacy_variant: None,
            writes: vec![],
            variants: BTreeMap::new(),
        }
    }
    pub fn text(&self) -> &str {
        &self.choices[self.selected]
    }
    pub fn spoken(&self) -> String {
        if self.role != "assistant" {
            return self.text().into();
        }
        let mut visible = VisibleReply::default();
        let mut out = String::new();
        visible.push(self.text(), |part| out.push_str(part));
        visible.finish(|part| out.push_str(part));
        out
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
    #[serde(default = "object", skip_serializing_if = "empty_config")]
    pub schemas: V,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub actor: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub root_writes: Vec<variables::Batch>,
}
#[derive(Clone, Serialize, Debug)]
pub struct World {
    pub facts: BTreeMap<String, (String, Fact)>,
    pub memories: Vec<(String, Fact)>,
    pub variables: V,
    #[serde(skip)]
    pub locks: BTreeSet<String>,
}
impl World {
    pub fn new(variables: V) -> Self {
        Self {
            variables,
            locks: BTreeSet::new(),
            facts: BTreeMap::new(),
            memories: vec![],
        }
    }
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
const PATCH_START: &str = "<UpdateVariable>";
const PATCH_END: &str = "</UpdateVariable>";

/// Expose dialogue without MVU payloads, even when a tag spans model chunks.
/// Only keep a possible tag prefix between chunks. An unclosed block is hidden.
#[derive(Default)]
pub struct VisibleReply {
    pending: String,
    in_patch: bool,
}
impl VisibleReply {
    pub fn push(&mut self, piece: &str, mut emit: impl FnMut(&str)) {
        self.pending.push_str(piece);
        let mut rest = self.pending.as_str();
        loop {
            let tag = if self.in_patch {
                PATCH_END
            } else {
                PATCH_START
            };
            if let Some((body, tail)) = rest.split_once(tag) {
                if !self.in_patch && !body.is_empty() {
                    emit(body);
                }
                self.in_patch = !self.in_patch;
                rest = tail;
            } else {
                let keep = (1..tag.len())
                    .rev()
                    .find(|&len| rest.ends_with(&tag[..len]))
                    .unwrap_or(0);
                let body = &rest[..rest.len() - keep];
                if !self.in_patch && !body.is_empty() {
                    emit(body);
                }
                self.pending.drain(..self.pending.len() - keep);
                break;
            }
        }
    }

    pub fn finish(self, emit: impl FnOnce(&str)) {
        if !self.in_patch && !self.pending.is_empty() {
            emit(&self.pending);
        }
    }
}

pub fn extract_patch(text: &str) -> Result<(String, V)> {
    let mut visible = String::new();
    let mut rest = text;
    let mut patches = Vec::new();
    let mut found = false;
    while let Some((body, tail)) = rest.split_once(PATCH_START) {
        found = true;
        visible.push_str(body);
        let (raw, end) = tail.split_once(PATCH_END).ok_or("变量标签未闭合")?;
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
            t.skipped = true;
            turns.push(t);
        }
        let ext = &data["extensions"]["native_tavern"];
        let mut compatibility = a["compat"].as_object().cloned().unwrap_or_default();
        compatibility.entry("embedded").or_insert(json!(true));
        let mut save = Self {
            schemas: ext.get("schemas").cloned().unwrap_or_else(object),
            actor: s(data, "name").to_owned(),
            root_writes: vec![],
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
            compat: V::Object(compatibility),
            managed: serde_json::from_value(
                ext["managed"]
                    .as_array()
                    .cloned()
                    .map(V::Array)
                    .unwrap_or(json!([])),
            )?,
        };
        if !save.turns.is_empty() {
            save.capture_reply(0)?;
        }
        save.validate()?;
        Ok(save)
    }
    pub fn validate(&self) -> Result<()> {
        self.validated_world().map(|_| ())
    }
    pub fn validated_world(&self) -> Result<World> {
        if self.id.is_empty()
            || self.name.trim().is_empty()
            || !self.variables.is_object()
            || serde_json::to_vec(&self.variables)?.len() > 262144
        {
            return Err("存档无效".into());
        }
        self.initial.validate(&[])?;
        let mut transactions = BTreeSet::new();
        if self
            .batches()
            .any(|b| b.transaction_id.is_empty() || !transactions.insert(&b.transaction_id))
        {
            return Err("重复的变量事务".into());
        }
        self.corrections()?;
        let mut ids = BTreeSet::new();
        for t in &self.turns {
            if !ids.insert(&t.id)
                || t.id.is_empty()
                || t.selected >= t.choices.len()
                || !matches!(t.role.as_str(), "user" | "assistant")
            {
                return Err("消息无效".into());
            }
            if t.legacy_variant.is_some_and(|n| n >= t.choices.len())
                || t.variants.keys().any(|n| *n >= t.choices.len())
                || t.writes.iter().any(|b| {
                    b.message_id != t.id
                        || !(0..t.choices.len()).any(|n| t.variant_at(n) == b.variant_id)
                })
            {
                return Err("变量与消息候选不匹配".into());
            }
            if let Some(d) = &t.delta {
                d.validate(&self.managed)?
            }
            if let Some(d) = &t.correction {
                d.validate(&[])?
            }
        }
        self.world()
    }
    pub fn world(&self) -> Result<World> {
        let mut w = World::new(self.variables.clone());
        self.fold_variables(&mut w, self.turns.len())?;
        w.merge("initial", &self.initial, true);
        for t in self.turns.iter().filter(|t| !t.hidden) {
            if let Some(d) = &t.delta {
                w.merge(&t.id, d, false)
            }
            if let Some(d) = &t.correction {
                w.merge(&t.id, d, true)
            }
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
            t.reset_derived();
            t.clear_legacy();
            t.writes.clear();
        }
    }
    /// Returns false when selecting the current reply made no changes.
    pub fn modify(&mut self, a: &V) -> Result<bool> {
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
                self.capture_reply(i)?;
                self.turns[i].skipped = true;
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
            "script" => return self.write_variables("plugin", a).map(|()| true),
            "ec_correct" | "ec_undo" => return self.write_variables("user", a).map(|()| true),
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
                if action == "select" {
                    let n = a["index"].as_u64().ok_or("缺少候选索引")? as usize;
                    indices.retain(|&i| self.turns[i].selected != n);
                    if indices.is_empty() {
                        return Ok(false);
                    }
                }
                let first = indices[0];
                if action != "bookmark" {
                    self.invalidate(first + 1);
                }
                for i in indices.into_iter().rev() {
                    if action == "delete" {
                        self.turns.remove(i);
                        continue;
                    }
                    let t = &mut self.turns[i];
                    match action {
                        "hide" => t.hidden = !t.hidden,
                        "bookmark" => t.bookmark = !t.bookmark,
                        "edit" => {
                            let old = t.variant();
                            t.writes.retain(|b| b.variant_id != old);
                            if t.legacy_active() {
                                t.clear_legacy();
                            }
                            t.variants.insert(t.selected, uid());
                            t.choices[t.selected] = nonempty(a, "text")?;
                        }
                        "select" => {
                            let n = a["index"].as_u64().ok_or("缺少候选索引")? as usize;
                            if n >= t.choices.len() {
                                return Err("候选索引无效".into());
                            }
                            t.select(n);
                        }
                        _ => unreachable!(),
                    }
                }
                if action != "bookmark" && action != "delete" {
                    self.turns[first].reset_derived();
                    self.capture_reply(first)?;
                }
            }
            _ => return Err("未知操作".into()),
        }
        self.validate()?;
        Ok(true)
    }
}

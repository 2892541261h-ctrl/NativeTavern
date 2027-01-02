//! Variable transactions are scoped to one reply. The native caller supplies the
//! source. Nothing inside a JSON Patch can grant correction privileges.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Batch {
    pub transaction_id: String,
    pub message_id: String,
    pub variant_id: String,
    pub source: String,
    pub patch: V,
    #[serde(default)]
    pub lock: bool,
    #[serde(default)]
    pub undo: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub request_id: String,
    #[serde(default)]
    pub actor: String,
}

#[derive(Debug)]
pub struct Denied {
    pub save_id: String,
    pub revision: i64,
    pub batch: Batch,
}
impl std::fmt::Display for Denied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "变量操作已拒绝。{}", self.batch.reason)
    }
}
impl std::error::Error for Denied {}

pub fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

// An array append (/-) or a new object key has no value in either view.
// The parent must still be visible. Only compare the target's contents, so
// unrelated private fields in the same component don't block public writes.
fn accessible(full: &V, visible: &V, path: &str) -> bool {
    path.rsplit_once('/').is_some_and(|(parent, _)| {
        path.starts_with('/')
            && visible.pointer(parent).is_some()
            && full.pointer(path) == visible.pointer(path)
    })
}

fn lists(before: &V, after: &V) -> Result<()> {
    if let Some(items) = before.as_array() {
        if !after.as_array().is_some_and(|v| v.starts_with(items)) {
            return Err("列表只能追加，不能修改已有条目".into());
        }
    } else if let Some(map) = before.as_object() {
        for (k, v) in map {
            if v != &after[k] {
                lists(v, &after[k])?;
            }
        }
    }
    Ok(())
}

impl Batch {
    fn new(turn: Option<&Turn>, source: &str, patch: V) -> Self {
        Self {
            transaction_id: uid(),
            message_id: turn.map_or("initial", |t| &t.id).into(),
            variant_id: turn.map_or_else(|| "initial".into(), Turn::variant),
            source: source.into(),
            patch,
            lock: false,
            undo: String::new(),
            reason: String::new(),
            request_id: String::new(),
            actor: "player".into(),
        }
    }
    fn apply(&self, schemas: &V, w: &mut World) -> Result<()> {
        let manual = self.source == "user";
        if !matches!(self.source.as_str(), "ai" | "user" | "plugin" | "command")
            || (!manual && (self.lock || !self.undo.is_empty()))
        {
            return Err("无效的变量来源或权限".into());
        }
        let ops = self.patch.as_array().ok_or("需要 JSON Patch 数组")?;
        if ops.len() > 128 || serde_json::to_vec(&self.patch)?.len() > 262144 {
            return Err("单次变量操作超过限制".into());
        }
        if manual && (ops.len() != 1 || ops[0]["op"] != "add") {
            return Err("一次只能纠正一个字段".into());
        }
        let mut next = w.variables.clone();
        for op in ops {
            let path = s(op, "path");
            let actor = if self.source == "ai" {
                &self.actor
            } else {
                "player"
            };
            let before = next.clone();
            if !manual {
                let visible = schema::visible(schemas, &before, actor);
                for key in ["path", "from"] {
                    if let Some(p) = op[key].as_str() {
                        if !accessible(&before, &visible, p) {
                            return Err("不能读取或覆盖不可见字段".into());
                        }
                    }
                }
            }
            patch_variables(&mut next, &json!([op]))?;
            if !manual {
                for lock in &w.locks {
                    if next.pointer(lock) != before.pointer(lock) {
                        return Err(format!("用户已锁定字段 {lock}").into());
                    }
                }
                if !accessible(&next, &schema::visible(schemas, &next, actor), path) {
                    return Err("不能写入不可见字段".into());
                }
                lists(&before, &next)?;
            }
            schema::check(schemas, &before, &next, &self.source)?;
        }
        // Two small increments may exceed a field's limit for the whole transaction.
        if ops.len() > 1 {
            schema::check(schemas, &w.variables, &next, &self.source)?;
        }
        if manual {
            let path = nonempty(&ops[0], "path")?;
            if self.lock {
                w.locks.insert(path);
            } else {
                w.locks.remove(&path);
            }
        }
        w.variables = next;
        Ok(())
    }
}

impl Turn {
    pub fn select(&mut self, n: usize) {
        if !self.patch.is_null() || !self.script.is_null() {
            self.legacy_variant.get_or_insert(self.selected);
        }
        self.selected = n;
    }
    pub fn legacy_active(&self) -> bool {
        self.legacy_variant.is_none_or(|n| n == self.selected)
    }
    pub fn legacy_patches(&self) -> impl Iterator<Item = &V> {
        [&self.patch, &self.script]
            .into_iter()
            .filter(|patch| self.legacy_active() && !patch.is_null())
    }
    pub fn clear_legacy(&mut self) {
        self.legacy_variant = None;
        self.script = V::Null;
        self.patch = V::Null;
    }
    pub fn variant(&self) -> String {
        self.variant_at(self.selected)
    }
    pub fn variant_at(&self, n: usize) -> String {
        self.variants
            .get(&n)
            .cloned()
            .unwrap_or_else(|| format!("{}:{}", self.id, n))
    }
    pub fn active_writes(&self) -> impl Iterator<Item = &Batch> {
        let id = self.variant();
        self.writes
            .iter()
            .filter(move |b| b.variant_id == id && b.reason.is_empty())
    }
    pub fn reset_derived(&mut self) {
        self.delta = None;
        self.skipped = false;
        self.hits.clear();
        self.correction = None;
    }
}
impl Save {
    pub fn batches(&self) -> impl Iterator<Item = &Batch> {
        self.root_writes
            .iter()
            .chain(self.turns.iter().flat_map(|t| &t.writes))
    }
    pub fn active_batches(&self) -> impl Iterator<Item = &Batch> {
        self.root_writes.iter().chain(
            self.turns
                .iter()
                .filter(|t| !t.hidden)
                .flat_map(Turn::active_writes),
        )
    }
    pub fn corrections(&self) -> Result<Vec<&Batch>> {
        let mut stack: Vec<&Batch> = vec![];
        for b in self.active_batches() {
            if !b.undo.is_empty() {
                if b.source != "user"
                    || stack.pop().is_none_or(|last| last.transaction_id != b.undo)
                {
                    return Err("纠错撤销记录不一致".into());
                }
            } else if b.source == "user" {
                stack.push(b);
            }
        }
        Ok(stack)
    }
    pub fn fold_variables(&self, w: &mut World, until: usize) -> Result<()> {
        schema::validate(&self.schemas, &self.variables)?;
        let turns = || self.turns.iter().take(until).filter(|t| !t.hidden);
        let undone: BTreeSet<_> = self
            .root_writes
            .iter()
            .chain(turns().flat_map(Turn::active_writes))
            .filter(|b| !b.undo.is_empty())
            .map(|b| b.undo.as_str())
            .collect();
        let apply = |w: &mut World, b: &Batch| -> Result<()> {
            if b.undo.is_empty()
                && b.reason.is_empty()
                && !undone.contains(b.transaction_id.as_str())
            {
                b.apply(&self.schemas, w)?;
            }
            Ok(())
        };
        for b in &self.root_writes {
            apply(w, b)?;
        }
        for t in turns() {
            // v0.2 saves still contain the original untyped patch and script columns.
            for patch in t.legacy_patches() {
                if self.schemas != object() || !w.locks.is_empty() {
                    return Err("旧式补丁不能用于受保护变量".into());
                }
                patch_variables(&mut w.variables, patch)?;
            }
            for b in t.active_writes() {
                apply(w, b)?;
            }
        }
        Ok(())
    }
    pub fn write_variables(&mut self, source: &str, a: &V) -> Result<()> {
        if self.pending().is_some() {
            return Err("请先完成推演".into());
        }
        let mut w = self.world()?;
        let turn = self.turns.iter().rev().find(|t| !t.hidden);
        let mut b = Batch::new(turn, source, a["patch"].clone());
        b.request_id = s(a, "request_id").into();
        if source == "user" {
            if a["action"] == "ec_undo" {
                let last = *self.corrections()?.last().ok_or("没有可以撤销的纠错")?;
                b.undo = last.transaction_id.clone();
                b.patch = json!([]);
            } else {
                let path = nonempty(a, "path")?;
                let value = a.get("value").ok_or("缺少纠错值")?;
                b.patch = json!([{"op":"add","path":path,"value":value}]);
                b.lock = a["lock"] == true;
            }
        }
        if b.undo.is_empty() {
            if let Err(e) = b.apply(&self.schemas, &mut w) {
                b.reason = e.to_string();
                return Err(Box::new(Denied {
                    save_id: self.id.clone(),
                    revision: self.revision,
                    batch: b,
                }));
            }
        }
        if let Some(t) = self.turns.iter_mut().rev().find(|t| !t.hidden) {
            t.writes.push(b);
        } else {
            self.root_writes.push(b);
        }
        self.validate()
    }
    // Simulation and roleplay are separate model calls. A simulation may
    // contribute memories but never replace a locked world fact.
    pub fn set_simulation(&mut self, i: usize, mut d: Delta) -> Result<()> {
        d.validate(&self.managed)?;
        let w = self.fork(i).world()?;
        let mut denied = vec![];
        d.facts.retain(|key,value| {
            if let Some((_,old))=w.facts.get(key).filter(|(_,old)|old.locked) {
                if json!(old)!=json!(value) {
                    denied.push(json!({"op":"replace","path":format!("/facts/{}",escape(key)),"value":value}));
                }
                false
            } else {true}
        });
        let t = &mut self.turns[i];
        if !denied.is_empty() {
            let mut b = Batch::new(Some(t), "ai", V::Array(denied));
            b.reason = "推演不能改写锁定的世界事实".into();
            t.writes.push(b);
        }
        t.delta = Some(d);
        Ok(())
    }

    // Materialize each AI batch once. A rejected batch stays associated with its
    // candidate but is never applied, including on simulation retry and reopen.
    pub fn capture_reply(&mut self, i: usize) -> Result<()> {
        let t = &self.turns[i];
        if t.hidden
            || t.role != "assistant"
            || (t.legacy_active() && !t.patch.is_null())
            || t.writes
                .iter()
                .any(|b| b.source == "ai" && b.variant_id == t.variant())
        {
            return Ok(());
        }
        let mut b = match extract_patch(t.text()) {
            Ok((_, V::Null)) => return Ok(()),
            Ok((_, patch)) => Batch::new(Some(t), "ai", patch),
            Err(error) => {
                let mut rejected = Batch::new(Some(t), "ai", json!([]));
                rejected.reason = format!("无法解析变量补丁。{error}");
                self.turns[i].writes.insert(0, rejected);
                return Ok(());
            }
        };
        b.actor = self.actor.clone();
        let mut w = World::new(self.variables.clone());
        self.fold_variables(&mut w, i)?;
        if let Err(e) = b.apply(&self.schemas, &mut w) {
            b.reason = e.to_string();
        }
        self.turns[i].writes.insert(0, b);
        Ok(())
    }
}

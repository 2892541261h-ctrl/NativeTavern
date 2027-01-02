//! The story event log determines which candidate is active. This independent,
//! append-only journal also records denied requests that have no story revision.
use crate::*;
use rusqlite::{params, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};
use variables::Batch;

fn append(c: &Connection, id: &str, revision: i64, entry: V) -> Result<()> {
    c.execute(
        "INSERT INTO ec_log(save_id,sequence,revision,time,entry)
        SELECT ?1,coalesce(max(sequence),0)+1,?2,unixepoch(),?3 FROM ec_log WHERE save_id=?1",
        params![id, revision, entry.to_string()],
    )?;
    Ok(())
}
pub fn reject(c: &Connection, denial: &variables::Denied) -> Result<()> {
    append(
        c,
        &denial.save_id,
        denial.revision,
        json!({"batch":denial.batch,"denied":true}),
    )
}
pub fn duplicate(c: &Connection, id: &str, key: &str) -> Result<Option<Batch>> {
    let row:Option<String>=c.query_row(
        "SELECT entry FROM ec_log WHERE save_id=? AND json_extract(entry,'$.batch.request_id')=? LIMIT 1",
        params![id,key],|r|r.get(0)).optional()?;
    row.map(|raw| {
        let entry: V = serde_json::from_str(&raw)?;
        Ok(serde_json::from_value(entry["batch"].clone())?)
    })
    .transpose()
}
pub fn write(c: &Connection, previous: Option<&Save>, save: &Save, action: &str) -> Result<()> {
    let old: BTreeSet<_> = previous
        .into_iter()
        .flat_map(Save::batches)
        .map(|b| &b.transaction_id)
        .collect();
    let push = |v| append(c, &save.id, save.revision, v);
    let mut current = if let Some(before) = previous {
        before.world()?.variables
    } else {
        push(json!({"initial":save.variables,"action":action}))?;
        save.variables.clone()
    };
    for batch in save.batches().filter(|b| !old.contains(&b.transaction_id)) {
        // A rollback can reactivate a batch already archived by an edit or deletion.
        if action == "rollback" {
            continue;
        }
        push(json!({"batch":batch}))?;
    }
    let after = save.world()?.variables;
    if current != after {
        let patch = json_patch::diff(&current, &after);
        push(delta_entry(previous, save, action, &patch))?;
        json_patch::patch(&mut current, &patch)?;
        if current != after {
            return Err("变量回放失败".into());
        }
    }
    Ok(())
}

fn delta_entry(previous: Option<&Save>, save: &Save, action: &str, patch: &json_patch::Patch) -> V {
    let changed = previous
        .and_then(|before| {
            before
                .turns
                .iter()
                .zip(&save.turns)
                .find(|(a, b)| a.id != b.id || a.hidden != b.hidden || a.variant() != b.variant())
                .map(|(a, b)| if action == "delete" { a } else { b })
                .or_else(|| before.turns.get(save.turns.len()))
        })
        .or_else(|| save.turns.last());
    json!({"delta":patch,"action":action,
            "message_id":changed.map_or("initial",|t|t.id.as_str()),
            "variant_id":changed.map_or_else(||"initial".into(),Turn::variant)})
}

pub fn archive(c: &Connection, id: &str) -> Result<V> {
    let mut st = c.prepare(
        "SELECT sequence,revision,time,entry FROM ec_log WHERE save_id=? ORDER BY sequence",
    )?;
    let mut rows = st.query([id])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let entry: V = serde_json::from_str(&r.get::<_, String>(3)?)?;
        out.push(
            json!({"sequence":r.get::<_,i64>(0)?,"revision":r.get::<_,i64>(1)?,
            "time":r.get::<_,i64>(2)?,"entry":entry}),
        );
    }
    Ok(V::Array(out))
}

// During restore the story is already being replayed. Check batches while
// their messages still exist, even if a later edit or deletion removes them.
// Standalone denials did not create a story revision and have no counterpart.
pub struct StoryAudit<'a> {
    expected: BTreeMap<&'a str, (i64, &'a V)>,
    seen: BTreeSet<&'a str>,
    baseline: Option<(i64, &'a str)>,
    deltas: BTreeMap<i64, &'a V>,
    variables: V,
    previous: Option<Save>,
}
impl<'a> StoryAudit<'a> {
    pub fn new(log: &'a V, save: &Save) -> Result<Self> {
        // v2/v3 imports start their journal at the migration revision, which
        // may be long after the first story event. Older JSON has no journal.
        let rows = arr(log);
        let baseline = if let Some(first) = rows.first() {
            let revision = first["revision"].as_i64().ok_or("缺少变量版本")?;
            let action = s(&first["entry"], "action");
            if !(1..=save.revision).contains(&revision)
                || (action == "migration" && !save.actor.is_empty())
                || (action != "migration" && revision != 1)
            {
                return Err("变量日志起始版本无效".into());
            }
            Some((revision, action))
        } else {
            None
        };
        let mut deltas = BTreeMap::new();
        for (i, row) in rows.iter().enumerate() {
            let e = &row["entry"];
            if row["sequence"].as_u64() != Some(i as u64 + 1)
                || e.get("initial").is_some() != (i == 0)
                || ["initial", "batch", "delta"]
                    .iter()
                    .filter(|k| e.get(**k).is_some())
                    .count()
                    != 1
            {
                return Err("变量日志条目无效或顺序错误".into());
            }
            if e.get("delta").is_some() {
                let revision = row["revision"].as_i64().ok_or("缺少变量版本")?;
                if deltas.insert(revision, e).is_some() {
                    return Err("同一版本存在多条变量差异".into());
                }
            }
        }
        let expected = arr(log)
            .iter()
            .filter(|r| r["entry"]["denied"] != true)
            .filter_map(|r| {
                let b = r["entry"].get("batch")?;
                Some((s(b, "transaction_id"), (r["revision"].as_i64()?, b)))
            })
            .collect();
        Ok(Self {
            expected,
            seen: BTreeSet::new(),
            baseline,
            deltas,
            variables: save.variables.clone(),
            previous: None,
        })
    }
    pub fn check(&mut self, story: &V, revision: i64, action: &str, save: &Save) -> Result<()> {
        let snapshot: Save = serde::Deserialize::deserialize(story)?;
        if snapshot.variables != save.variables
            || snapshot.schemas != save.schemas
            || snapshot.actor != save.actor
        {
            return Err("存档的变量初值、角色或组件规则在历史中发生变化".into());
        }
        let world = snapshot.validated_world()?;
        if let Some((start, origin)) = self.baseline.filter(|(start, _)| revision >= *start) {
            if revision == start && origin != "migration" && origin != action {
                return Err("变量日志与剧情起始操作不一致".into());
            }
            let delta = self.deltas.remove(&revision);
            let changed = world.variables != self.variables;
            if changed != delta.is_some() {
                return Err(format!("版本 {revision} 的变量差异缺失或多余").into());
            }
            if let Some(entry) = delta {
                let action = if revision == start { origin } else { action };
                let patch = json_patch::diff(&self.variables, &world.variables);
                if *entry != delta_entry(self.previous.as_ref(), &snapshot, action, &patch) {
                    return Err(format!("版本 {revision} 的变量差异与剧情不一致").into());
                }
                self.variables = world.variables;
            }
            self.previous = Some(snapshot);
        }
        let turns = arr(&story["turns"]).iter().flat_map(|t| arr(&t["writes"]));
        for batch in arr(&story["root_writes"]).iter().chain(turns) {
            let (id, (first, logged)) = self
                .expected
                .get_key_value(s(batch, "transaction_id"))
                .ok_or("历史消息缺少变量事务")?;
            if *logged != batch || (self.seen.insert(*id) && *first != revision) {
                return Err("历史消息与变量事务不匹配".into());
            }
        }
        Ok(())
    }
    pub fn finish(self) -> Result<()> {
        if self.expected.len() != self.seen.len() || !self.deltas.is_empty() {
            return Err("变量事务找不到对应消息".into());
        }
        Ok(())
    }
}

pub fn restore(c: &Connection, save: &Save, backup: &V) -> Result<()> {
    if let Some(logs) = backup.get("ec_log") {
        let rows = logs[&save.id].as_array().ok_or("缺少变量历史")?;
        let mut st = c.prepare("INSERT INTO ec_log VALUES(?,?,?,?,?)")?;
        for row in rows {
            st.execute(params![
                save.id,
                row["sequence"].as_i64(),
                row["revision"].as_i64(),
                row["time"].as_i64(),
                row["entry"].to_string()
            ])?;
        }
    } else {
        if save.batches().next().is_some() || !save.actor.is_empty() || save.schemas != object() {
            return Err("缺少变量历史".into());
        }
        write(c, None, save, "migration")?;
    }
    verify(c, save)
}

pub fn verify(c: &Connection, save: &Save) -> Result<()> {
    let log = archive(c, &save.id)?;
    let mut state = V::Null;
    let mut batches = BTreeMap::new();
    let mut rev = 0;
    for (i, row) in arr(&log).iter().enumerate() {
        let next = row["revision"].as_i64().ok_or("缺少变量版本")?;
        if row["sequence"].as_u64() != Some(i as u64 + 1)
            || next < rev
            || next > save.revision
            || row["time"].as_i64().unwrap_or_default() <= 0
        {
            return Err("变量历史不连续".into());
        }
        rev = next;
        let e = &row["entry"];
        if i == 0 {
            if e["initial"] != save.variables {
                return Err("变量初始值不匹配".into());
            }
            state = e["initial"].clone();
        } else if let Some(v) = e.get("batch") {
            let b: Batch = serde_json::from_value(v.clone())?;
            if b.transaction_id.is_empty()
                || (e["denied"] == true && b.reason.is_empty())
                || batches.insert(b.transaction_id, v).is_some()
            {
                return Err("变量事务历史不一致".into());
            }
        } else if let Some(delta) = e.get("delta") {
            if arr(delta)
                .iter()
                .any(|op| !matches!(s(op, "op"), "add" | "replace" | "remove"))
            {
                return Err("变量回放操作无效".into());
            }
            json_patch::patch(
                &mut state,
                &serde_json::from_value::<json_patch::Patch>(delta.clone())?,
            )?;
            schema::validate(&save.schemas, &state)?;
        } else {
            return Err("未知的变量事件".into());
        }
    }
    for b in save.batches() {
        if batches.get(&b.transaction_id).copied() != Some(&json!(b)) {
            return Err("变量事务与消息不匹配".into());
        }
    }
    if state != save.world()?.variables {
        return Err("变量历史与存档不一致".into());
    }
    Ok(())
}

pub fn history(c: &Connection, save: &Save) -> Result<V> {
    let log = archive(c, &save.id)?;
    let mut records = vec![];
    let mut undo_targets = BTreeMap::new();
    for row in arr(&log) {
        let e = &row["entry"];
        let mut batch = e["batch"].clone();
        let mut ops = arr(&batch["patch"]).to_vec();
        let undo = s(&batch, "undo");
        if !undo.is_empty() {
            let path = undo_targets.get(undo).cloned().unwrap_or_default();
            ops = vec![json!({"op":"undo","path":path})];
        } else if batch.is_object() {
            if batch["source"] == "user" {
                undo_targets.insert(
                    s(&batch, "transaction_id").to_owned(),
                    s(&batch["patch"][0], "path").to_owned(),
                );
            }
            if ops.is_empty() && !s(&batch, "reason").is_empty() {
                ops.push(json!({"op":"reject","path":""}));
            }
        } else {
            let action = s(e, "action");
            if e.get("initial").is_some() {
                ops = vec![json!({"op":"initial","path":"","value":e["initial"]})];
            } else if matches!(
                action,
                "select"
                    | "regenerate"
                    | "continue"
                    | "delete"
                    | "edit"
                    | "hide"
                    | "branch"
                    | "rollback"
                    | "migration"
                    | "correct"
                    | "memory"
            ) {
                ops = arr(&e["delta"])
                    .iter()
                    .map(|op| json!({"op":action,"path":op["path"],"value":op["value"]}))
                    .collect();
            } else {
                continue;
            }
            batch = json!({"source":if e.get("initial").is_some() {"card"} else {"system"},
                "message_id":e["message_id"].as_str().unwrap_or("initial"),
                "variant_id":e["variant_id"].as_str().unwrap_or("initial"),
                "transaction_id":format!("{}:{}",save.id,row["sequence"]),"reason":""});
        }
        for op in ops {
            let path = s(&op, "path");
            let operation = if batch["source"] == "user" && batch["undo"] == "" {
                "correct"
            } else {
                s(&op, "op")
            };
            records.push(json!({"branch_id":save.id,"revision":row["revision"],"time":row["time"],
                "sequence":records.len()+1,"source":batch["source"],"message_id":batch["message_id"],
                "variant_id":batch["variant_id"],"transaction_id":batch["transaction_id"],
                "operation":operation,"path":path,"value":op["value"],"from":op["from"],
                "reason":batch["reason"],"schema_version":schema::version(&save.schemas,path)}));
        }
    }
    records.reverse();
    Ok(V::Array(records))
}

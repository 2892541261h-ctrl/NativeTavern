pub use crate::migrate::open;
use crate::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};
pub fn get(c: &Connection, id: &str, kind: &str) -> Result<V> {
    if id.is_empty() {
        return Ok(object());
    }
    let raw: Option<String> = c
        .query_row(
            "SELECT body FROM library WHERE id=? AND kind=?",
            [id, kind],
            |r| r.get(0),
        )
        .optional()?;
    Ok(serde_json::from_str(raw.as_deref().unwrap_or("{}"))?)
}
pub fn put(c: &Connection, a: &V) -> Result<V> {
    let (body, report) = import::parse(a)?;
    let kind = s(a, "kind");
    let id = if kind == "settings" {
        "settings".into()
    } else if s(a, "id").is_empty() {
        uid()
    } else {
        s(a, "id").to_owned()
    };
    let old_body = if id.is_empty() {
        object()
    } else {
        get(c, &id, kind)?
    };
    let n = c.execute(
        "INSERT INTO library(id,kind,body) VALUES(?,?,?)
        ON CONFLICT(id) DO UPDATE SET body=excluded.body WHERE library.kind=excluded.kind",
        params![id, kind, body.to_string()],
    )?;
    if n == 0 {
        return Err("类型不匹配".into());
    }
    if (kind == "settings"
        && (body["semantic_memory"] != true || old_body["embedding"] != body["embedding"]))
        || (kind == "connection"
            && get(c, "settings", "settings")?["embedding"].as_str() == Some(id.as_str())
            && (old_body["url"] != body["url"] || old_body["model"] != body["model"]))
    {
        c.execute("DELETE FROM embeddings", [])?;
    }
    Ok(json!({"id":id,"report":report}))
}
/// Import the bundled starter library as one all-or-nothing operation.
/// A process death during first launch must not leave a partial library that
/// suppresses the remaining starter records on the next launch.
pub fn seed(c: &Connection, a: &V) -> Result<V> {
    let populated: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM library)", [], |r| r.get(0))?;
    if populated {
        return Ok(json!({"seeded":false}));
    }
    let expected = ["card", "book", "preset", "persona"];
    let items = arr(&a["items"]);
    if items.len() != expected.len() {
        return Err("默认资料不完整".into());
    }
    let mut kinds = BTreeSet::new();
    for item in items {
        let kind = s(item, "kind");
        if !expected.contains(&kind) || !kinds.insert(kind) || !item["body"].is_object() {
            return Err("默认资料无效".into());
        }
    }
    for item in items {
        put(c, item)?;
    }
    Ok(json!({"seeded":true,"count":items.len()}))
}
pub fn load(c: &Connection, id: &str) -> Result<Save> {
    let raw: String = c.query_row("SELECT body FROM saves WHERE id=?", [id], |r| r.get(0))?;
    let mut save: Save = serde_json::from_str(&raw)?;
    let turns = ec::turns(c, id)?;
    if turns.len() != save.turns.len() {
        return Err("消息数量不一致".into());
    }
    save.turns = turns;
    save.validate()?;
    Ok(save)
}
pub fn search_terms(text: &str) -> String {
    let mut tokens = BTreeSet::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        if word.is_ascii() {
            tokens.insert(word.to_lowercase());
        } else {
            for c in word.chars() {
                tokens.insert(c.to_string());
            }
        }
    }
    tokens.into_iter().take(128).collect::<Vec<_>>().join(" ")
}
pub fn recall(c: &Connection, id: &str, text: &str) -> Result<BTreeSet<String>> {
    let q = search_terms(text)
        .split_whitespace()
        .map(|x| format!("\"{x}\""))
        .collect::<Vec<_>>()
        .join(" OR ");
    if q.is_empty() {
        return Ok(BTreeSet::new());
    }
    let mut stmt = c.prepare(
        "SELECT source FROM recall WHERE save_id=? AND recall MATCH ? ORDER BY rank LIMIT 100",
    )?;
    let rows = stmt.query_map([id, &q], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
pub fn search(c: &Connection, query: &str) -> Result<V> {
    let mut matches = object();
    let query = query.trim();
    if query.is_empty() {
        return Ok(matches);
    }
    let (sql, arg) = if query.chars().count() < 3 {
        ("SELECT save_id,turn_id,content FROM story_search WHERE instr(lower(content),lower(?1))>0 ORDER BY rowid DESC",query.to_owned())
    } else {
        (
            include_str!("search.sql"),
            format!("\"{}\"", query.replace('"', "\"\"")),
        )
    };
    let mut stmt = c.prepare(sql)?;
    let mut rows = stmt.query([arg])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if matches.get(id.as_str()).is_some() {
            continue;
        }
        let text: String = row.get(2)?;
        let start = text
            .to_lowercase()
            .find(&query.to_lowercase())
            .unwrap_or_default();
        let chars = text
            .char_indices()
            .take_while(|(offset, _)| *offset < start)
            .count();
        let snippet: String = text
            .chars()
            .skip(chars.saturating_sub(18))
            .take(76)
            .collect();
        matches[id.as_str()] = json!({"turn":row.get::<_,String>(1)?,"snippet":snippet});
    }
    Ok(matches)
}
pub fn index(c: &Connection, save: &Save) -> Result<()> {
    ec::write(c, save)?;
    c.execute("DELETE FROM story_search WHERE save_id=?", [&save.id])?;
    let mut messages =
        c.prepare("INSERT INTO story_search(save_id,turn_id,content) VALUES(?,?,?)")?;
    for t in save.turns.iter().filter(|t| !t.hidden) {
        messages.execute(params![save.id, t.id, t.spoken()])?;
    }
    c.execute("DELETE FROM recall WHERE save_id=?", [&save.id])?;
    let w = save.world()?;
    let mut stmt = c.prepare("INSERT INTO recall(save_id,source,content) VALUES(?,?,?)")?;
    for (id, f) in w.memories.iter().chain(w.facts.values()) {
        if !f.disabled {
            stmt.execute(params![save.id, id, search_terms(&f.text)])?;
        }
    }
    Ok(())
}
pub fn persist(c: &Connection, save: &mut Save, action: &str) -> Result<()> {
    save.validate()?;
    let old = save.revision;
    let previous = if old > 0 {
        Some(load(c, &save.id)?)
    } else {
        None
    };
    save.revision += 1;
    let raw = serde_json::to_string(save)?;
    if old == 0 {
        c.execute(
            "INSERT INTO saves VALUES(?,?,?,unixepoch())",
            params![save.id, save.revision, raw],
        )?;
    } else if c.execute(
        "UPDATE saves SET revision=?,body=?,updated=unixepoch() WHERE id=? AND revision=?",
        params![save.revision, raw, save.id, old],
    )? != 1
    {
        return Err("旧版本结果已丢弃".into());
    }
    let patch = json_patch::diff(
        &serde_json::to_value(&previous)?,
        &serde_json::to_value(&*save)?,
    );
    c.execute(
        "INSERT INTO events(save_id,revision,action,payload) VALUES(?,?,?,?)",
        params![
            save.id,
            save.revision,
            action,
            serde_json::to_string(&patch)?
        ],
    )?;
    if old == 0 || save.revision % 10 == 0 {
        c.execute(
            "INSERT INTO snapshots VALUES(?,?,?)",
            params![save.id, save.revision, raw],
        )?;
    }
    ledger::write(c, previous.as_ref(), save, action)?;
    index(c, save)?;
    let has_vectors: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM embeddings WHERE save_id=?)",
        [&save.id],
        |row| row.get(0),
    )?;
    if has_vectors {
        if let Ok(semantic) = prompt::semantic_context(c, save) {
            let current = arr(&semantic["documents"])
                .iter()
                .map(|document| (s(document, "id").to_owned(), s(document, "text").to_owned()))
                .collect::<BTreeMap<_, _>>();
            let _ = vector::purge_stale(c, &save.id, &current);
        }
    }
    Ok(())
}
pub fn history(c: &Connection, id: &str) -> Result<V> {
    let mut st =
        c.prepare("SELECT revision,action FROM events WHERE save_id=? ORDER BY revision DESC")?;
    let rows = st.query_map([id], |r| {
        Ok(json!({"revision":r.get::<_,i64>(0)?,"action":r.get::<_,String>(1)?}))
    })?;
    Ok(V::Array(rows.collect::<rusqlite::Result<_>>()?))
}
pub fn replay(c: &Connection, id: &str, n: i64) -> Result<Save> {
    let (start,raw):(i64,String)=c.query_row("SELECT revision,body FROM snapshots WHERE save_id=? AND revision<=? ORDER BY revision DESC LIMIT 1",
        params![id,n],|r|Ok((r.get(0)?,r.get(1)?)))?;
    let mut body: V = serde_json::from_str(&raw)?;
    let mut st=c.prepare("SELECT payload FROM events WHERE save_id=? AND revision>? AND revision<=? ORDER BY revision")?;
    let rows = st.query_map(params![id, start, n], |r| r.get::<_, String>(0))?;
    for row in rows {
        json_patch::patch(
            &mut body,
            &serde_json::from_str::<json_patch::Patch>(&row?)?,
        )?
    }
    let save: Save = serde_json::from_value(body)?;
    if save.revision != n || save.id != id {
        return Err("历史不完整".into());
    }
    save.validate()?;
    Ok(save)
}
pub fn list(c: &Connection, backup: bool) -> Result<V> {
    let mut lib = vec![];
    let mut saves = vec![];
    let mut logs = object();
    let mut ec_log = object();
    let mut st = c.prepare("SELECT l.id,l.kind,l.body,o.format,o.report FROM library l LEFT JOIN originals o ON l.id=o.id ORDER BY l.rowid DESC")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let body: V = serde_json::from_str(&r.get::<_, String>(2)?)?;
        let mut item = json!({"id":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,"body":body});
        if let Some(format) = r.get::<_, Option<String>>(3)? {
            item["format"] = json!(format);
            item["report"] = serde_json::from_str(&r.get::<_, String>(4)?)?;
        }
        lib.push(item);
    }
    let mut st = c.prepare("SELECT body FROM saves ORDER BY updated DESC,rowid DESC")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let save: Save = serde_json::from_str(&r.get::<_, String>(0)?)?;
        if backup {
            let mut st = c.prepare(
                "SELECT revision,action,payload FROM events WHERE save_id=? ORDER BY revision",
            )?;
            let mut events = vec![];
            let mut log = st.query([&save.id])?;
            while let Some(row) = log.next()? {
                let patch: V = serde_json::from_str(&row.get::<_, String>(2)?)?;
                events.push(json!({"revision":row.get::<_,i64>(0)?,"action":row.get::<_,String>(1)?,"patch":patch}));
            }
            logs[save.id.as_str()] = V::Array(events);
            ec_log[save.id.as_str()] = ledger::archive(c, &save.id)?;
            saves.push(serde_json::to_value(save)?)
        } else {
            let last = save
                .turns
                .iter()
                .rev()
                .find(|t| !t.hidden)
                .map(|t| t.spoken().chars().take(72).collect::<String>());
            saves.push(
                json!({"id":save.id,"name":save.name,"favorite":save.favorite,"card":save.card,
                "count":save.turns.len(),"last":last,"pending":save.pending().is_some()}),
            );
        }
    }
    let mut result = json!({"format":"NativeTavern/1","library":lib,"saves":saves,"events":logs});
    if backup {
        result["originals"] = exchange::archive(c)?;
        result["ec_log"] = ec_log;
    }
    Ok(result)
}
pub fn inspect_backup(b: &V) -> Result<V> {
    // Exercise the same inserts, replay, constraints and projections as a real
    // restore. No live database or model credentials are touched.
    let mut scratch = open(":memory:")?;
    let tx = scratch.transaction()?;
    replace(&tx, b)?;
    tx.commit()?;
    let saves = arr(&b["saves"]);
    Ok(json!({
        "library": arr(&b["library"]).len(), "saves": saves.len(),
        "messages": saves.iter().map(|s| arr(&s["turns"]).len()).sum::<usize>(),
        "events": saves.iter().map(|s| s["revision"].as_i64().unwrap_or_default()).sum::<i64>(),
        "originals": arr(&b["originals"]).len(),
        "legacy": b.get("ec_log").is_none() && !saves.is_empty()
    }))
}
pub fn restore(c: &Connection, b: &V) -> Result<V> {
    replace(c, b)?;
    list(c, false)
}
fn replace(c: &Connection, b: &V) -> Result<()> {
    if !b["events"].is_object()
        || b["format"] != "NativeTavern/1"
        || !b["library"].is_array()
        || !b["saves"].is_array()
    {
        return Err("备份格式错误".into());
    }
    let saves: BTreeSet<_> = arr(&b["saves"]).iter().map(|item| s(item, "id")).collect();
    if saves.len() != arr(&b["saves"]).len() {
        return Err("存档编号重复".into());
    }
    for key in ["events", "ec_log"] {
        if let Some(value) = b.get(key) {
            let logs = value.as_object().ok_or("备份日志格式错误")?;
            if logs.len() != saves.len() || logs.keys().any(|id| !saves.contains(id.as_str())) {
                return Err("存档与备份日志的编号不匹配".into());
            }
        }
    }
    c.execute_batch("DELETE FROM library; DELETE FROM saves; DELETE FROM recall;")?;
    let mut ids = BTreeSet::new();
    for item in arr(&b["library"]).iter().rev() {
        let id = nonempty(item, "id")?;
        let mut restored = item.clone();
        if s(item, "kind") == "settings" {
            restored["body"]["semantic_memory"] = json!(false);
        }
        if !ids.insert(id.clone()) || put(c, &restored)?["id"] != id {
            return Err("资料编号冲突".into());
        }
    }
    exchange::restore(c, b)?;
    for item in arr(&b["saves"]).iter().rev() {
        let save: Save = serde_json::from_value(item.clone())?;
        if get(c, &save.card, "card")? == object() {
            return Err("缺少角色卡".into());
        }
        save.validate()?;
        for (id, kind) in [
            (&save.persona, "persona"),
            (&save.preset, "preset"),
            (&save.book, "book"),
        ] {
            if !id.is_empty()
                && !c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM library WHERE id=? AND kind=?)",
                    params![id, kind],
                    |r| r.get::<_, bool>(0),
                )?
            {
                return Err("备份缺少引用的资料".into());
            }
        }
        let events = arr(&b["events"][save.id.as_str()]);
        if events.is_empty() || events.len() as i64 != save.revision {
            return Err("缺少历史记录".into());
        }
        c.execute(
            "INSERT INTO saves VALUES(?,?,?,unixepoch())",
            params![save.id, save.revision, serde_json::to_string(&save)?],
        )?;
        let mut current = V::Null;
        let mut audit = ledger::StoryAudit::new(&b["ec_log"][&save.id], &save)?;
        for (i, event) in events.iter().enumerate() {
            let n = i as i64 + 1;
            let patch = &event["patch"];
            // Only operations produced by json_patch::diff are accepted from archives.
            if event["revision"].as_i64() != Some(n)
                || !patch.is_array()
                || arr(patch)
                    .iter()
                    .any(|op| !matches!(s(op, "op"), "add" | "replace" | "remove"))
            {
                return Err("历史事件无效".into());
            }
            let ops: json_patch::Patch = serde_json::from_value(patch.clone())?;
            json_patch::patch(&mut current, &ops)?;
            if current["id"] != save.id
                || current["card"] != save.card
                || current["revision"].as_i64() != Some(n)
            {
                return Err("历史记录不匹配".into());
            }
            audit.check(&current, n, s(event, "action"), &save)?;
            c.execute(
                "INSERT INTO events(save_id,revision,action,payload) VALUES(?,?,?,?)",
                params![save.id, n, nonempty(event, "action")?, patch.to_string()],
            )?;
            if n == 1 || n % 10 == 0 {
                c.execute(
                    "INSERT INTO snapshots VALUES(?,?,?)",
                    params![save.id, n, current.to_string()],
                )?;
            }
        }
        audit.finish()?;
        if current != serde_json::to_value(&save)? {
            return Err("备份与历史不一致".into());
        }
        ledger::restore(c, &save, b)?;
        index(c, &save)?;
    }
    Ok(())
}

use crate::*;
use rusqlite::params;

pub fn write(c: &Connection, save: &Save) -> Result<()> {
    c.execute("DELETE FROM messages WHERE save_id=?", [&save.id])?;
    c.execute("DELETE FROM entities WHERE save_id=?", [&save.id])?;
    let mut msg = c.prepare("INSERT INTO messages VALUES(?,?,?,?,?,?,?)")?;
    let mut alt = c.prepare("INSERT INTO variants VALUES(?,?,?,?)")?;
    for (i, t) in save.turns.iter().enumerate() {
        let mut meta = serde_json::to_value(t)?;
        for k in ["id", "selected", "choices", "hidden", "role"] {
            meta.as_object_mut().unwrap().remove(k);
        }
        msg.execute(params![
            save.id,
            i,
            t.id,
            t.role,
            t.selected,
            t.hidden,
            meta.to_string()
        ])?;
        for (n, body) in t.choices.iter().enumerate() {
            alt.execute(params![save.id, t.id, n, body])?;
        }
    }
    let mut entity = c.prepare("INSERT OR IGNORE INTO entities VALUES(?,?,?)")?;
    let mut component = c.prepare("INSERT INTO components VALUES(?,?,?,?,?,?,?)")?;
    let mut add =
        |id: &str, kind: &str, name: &str, owner: &str, source: &str, payload: V| -> Result<()> {
            entity.execute(params![save.id, id, kind])?;
            component.execute(params![
                save.id,
                id,
                name,
                owner,
                source,
                save.revision,
                payload.to_string()
            ])?;
            Ok(())
        };
    let w = save.world()?;
    for (name, (source, f)) in &w.facts {
        let manual = save.turns.iter().any(|t| {
            t.id == *source
                && t.correction
                    .as_ref()
                    .is_some_and(|d| d.facts.contains_key(name))
        });
        let owner = if manual || f.locked {
            "user"
        } else if source == "initial" {
            "card"
        } else {
            "simulation"
        };
        add(
            &format!("fact:{name}"),
            &f.kind,
            "fact",
            owner,
            source,
            json!(f),
        )?;
    }
    for (i, (source, f)) in w.memories.iter().enumerate() {
        add(
            &format!("memory:{i}"),
            "memory",
            "memory",
            if f.locked { "user" } else { "memory" },
            source,
            json!(f),
        )?;
    }
    add(
        "world",
        "world",
        "variables",
        "script",
        "initial",
        w.variables.clone(),
    )?;
    for (name, value) in w.variables.as_object().unwrap() {
        let find = |op: &V| {
            ["path", "from"].iter().any(|key| {
                s(op, key)
                    .split('/')
                    .nth(1)
                    .is_some_and(|seg| seg.replace("~1", "/").replace("~0", "~") == *name)
            })
        };
        let source = save
            .turns
            .iter()
            .rev()
            .find(|t| !t.hidden && arr(&t.patch).iter().chain(arr(&t.script)).any(find))
            .map_or("initial", |t| t.id.as_str());
        add(
            "variables",
            "variables",
            name,
            if save.managed.contains(name) {
                "script"
            } else {
                "shared"
            },
            source,
            value.clone(),
        )?;
    }
    if let Some(items) = w.variables["entities"].as_object() {
        for (id, e) in items {
            if let Some(parts) = e["components"].as_object() {
                for (name, value) in parts {
                    add(
                        &format!("entity:{id}"),
                        s(e, "type"),
                        name,
                        "script",
                        save.turns
                            .iter()
                            .rev()
                            .find(|t| {
                                !t.hidden
                                    && arr(&t.patch)
                                        .iter()
                                        .chain(arr(&t.script))
                                        .any(|op| s(op, "path").starts_with("/entities"))
                            })
                            .map_or("initial", |t| t.id.as_str()),
                        value.clone(),
                    )?;
                }
            }
        }
    }
    Ok(())
}
pub fn turns(c: &Connection, id: &str) -> Result<Vec<Turn>> {
    let mut q=c.prepare("SELECT m.turn_id,m.role,m.selected,m.hidden,m.metadata,v.variant,v.content FROM messages m LEFT JOIN variants v USING(save_id,turn_id) WHERE m.save_id=? ORDER BY m.ordinal,v.variant")?;
    let mut rows = q.query([id])?;
    let mut out: Vec<Turn> = vec![];
    while let Some(row) = rows.next()? {
        let turn: String = row.get(0)?;
        if out.last().is_none_or(|t| t.id != turn) {
            let mut v: V = serde_json::from_str(&row.get::<_, String>(4)?)?;
            v["id"] = json!(turn);
            v["role"] = json!(row.get::<_, String>(1)?);
            v["selected"] = json!(row.get::<_, usize>(2)?);
            v["hidden"] = json!(row.get::<_, bool>(3)?);
            v["choices"] = json!([]);
            out.push(serde_json::from_value(v)?);
        }
        let t = out.last_mut().unwrap();
        if t.choices.len() != row.get::<_, usize>(5)? {
            return Err("候选序号不连续".into());
        }
        t.choices.push(row.get(6)?);
    }
    Ok(out)
}
pub fn components(c: &Connection, id: &str) -> Result<V> {
    let mut q=c.prepare("SELECT entity_id,kind,name,owner,source,revision,payload FROM entities JOIN components USING(save_id,entity_id) WHERE save_id=? ORDER BY entity_id,name")?;
    let mut rows = q.query([id])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let value: V = serde_json::from_str(&r.get::<_, String>(6)?)?;
        out.push(json!({"entity":r.get::<_,String>(0)?,"type":r.get::<_,String>(1)?,"name":r.get::<_,String>(2)?,"owner":r.get::<_,String>(3)?,"source":r.get::<_,String>(4)?,"revision":r.get::<_,i64>(5)?,"value":value}));
    }
    Ok(json!(out))
}

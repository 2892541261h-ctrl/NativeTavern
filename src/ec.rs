use crate::*;
use rusqlite::params;
use std::collections::{BTreeMap, BTreeSet};
use variables::escape;

// Index the last message to write each pointer once, in the same order as
// Save::fold_variables. Writes before the first message have source "initial".
struct Sources<'a> {
    turns: &'a [Turn],
    last: BTreeMap<&'a str, usize>,
}
impl<'a> Sources<'a> {
    fn new(save: &'a Save) -> Self {
        let undone: BTreeSet<_> = save
            .active_batches()
            .filter(|b| !b.undo.is_empty())
            .map(|b| b.undo.as_str())
            .collect();
        let mut last = BTreeMap::new();
        for (i, t) in save.turns.iter().enumerate().filter(|(_, t)| !t.hidden) {
            let writes = t
                .active_writes()
                .filter(|b| b.undo.is_empty() && !undone.contains(b.transaction_id.as_str()));
            let ops = t
                .legacy_patches()
                .flat_map(arr)
                .chain(writes.flat_map(|b| arr(&b.patch)));
            for op in ops {
                if op["op"] == "test" {
                    continue;
                }
                last.insert(s(op, "path"), i);
                // A copy only reads its source. A move also removes it.
                if op["op"] == "move" {
                    last.insert(s(op, "from"), i);
                }
            }
        }
        Self {
            turns: &save.turns,
            last,
        }
    }

    fn get(&self, path: &str) -> &'a str {
        // Compare escaped JSON pointers at segment boundaries. Replacing a
        // parent writes all its components, and a field write updates its parent.
        let ancestors =
            std::iter::successors(Some(path), |p| p.rsplit_once('/').map(|(parent, _)| parent));
        let prefix = format!("{path}/");
        let descendants = self
            .last
            .range(prefix.as_str()..)
            .take_while(|(p, _)| p.starts_with(&prefix))
            .map(|(_, i)| i);
        ancestors
            .filter_map(|p| self.last.get(p))
            .chain(descendants)
            .max()
            .map_or("initial", |&i| &self.turns[i].id)
    }
}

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
    let sources = Sources::new(save);
    add(
        "world",
        "world",
        "variables",
        "script",
        sources.get(""),
        w.variables.clone(),
    )?;
    for (name, value) in w.variables.as_object().unwrap() {
        add(
            "variables",
            "variables",
            name,
            if save.managed.contains(name) {
                "script"
            } else {
                "shared"
            },
            sources.get(&format!("/{}", escape(name))),
            value.clone(),
        )?;
    }
    if let Some(items) = w.variables["entities"].as_object() {
        for (id, e) in items {
            if let Some(parts) = e["components"].as_object() {
                let path = format!("/entities/{}/components", escape(id));
                for (name, value) in parts {
                    add(
                        &format!("entity:{id}"),
                        s(e, "type"),
                        name,
                        "script",
                        sources.get(&format!("{path}/{}", escape(name))),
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
    let schemas: V = serde_json::from_str(&c.query_row(
        "SELECT coalesce(json_extract(body,'$.schemas'),'{}') FROM saves WHERE id=?",
        [id],
        |r| r.get::<_, String>(0),
    )?)?;
    let mut q=c.prepare("SELECT entity_id,kind,name,owner,source,revision,payload FROM entities JOIN components USING(save_id,entity_id) WHERE save_id=? ORDER BY entity_id,name")?;
    let mut rows = q.query([id])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let entity: String = r.get(0)?;
        let name: String = r.get(2)?;
        let version = if entity.starts_with("entity:") {
            schemas[&name]["version"].as_u64().unwrap_or(0)
        } else {
            0
        };
        let value: V = serde_json::from_str(&r.get::<_, String>(6)?)?;
        out.push(json!({
            "entity":entity, "type":r.get::<_,String>(1)?, "name":name,
            "owner":r.get::<_,String>(3)?, "source":r.get::<_,String>(4)?,
            "revision":r.get::<_,i64>(5)?, "schema_version":version, "value":value
        }));
    }
    Ok(V::Array(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_tracks_exact_entities_components_and_versions() -> Result<()> {
        let mut save = Save::new(&json!({"card":"test"}), &json!({"name":"test"}))?;
        save.schemas = json!({"p/~1":{"version":7,"fields":{"x":{"type":"integer"}}}});
        save.variables = json!({"entities":{
            "a/~":{"type":"npc","components":{"p/~1":{"x":0},"p/~10":{}}},
            "a/~b":{"type":"npc","components":{"p/~1":{"x":0}}}
        }});
        save.turns.push(Turn::new("user", "one".into()));
        save.write_variables(
            "command",
            &json!({"patch":[{
                "op":"replace","path":"/entities/a~1~0/components",
                "value":{"p/~1":{"x":1},"p/~10":{}}
            }]}),
        )?;
        save.turns.push(Turn::new("user", "two".into()));
        save.write_variables(
            "plugin",
            &json!({"patch":[
                {"op":"copy","from":"/entities/a~1~0/components/p~1~01/x","path":"/p~1~01"},
                {"op":"add","path":"/entities/a~1~0/components/p~1~010/y","value":2}
            ]}),
        )?;
        let c = db::open(":memory:")?;
        db::persist(&c, &mut save, "create")?;
        let rows = components(&c, &save.id)?;
        for (id, name, source, version) in [
            ("entity:a/~", "p/~1", save.turns[0].id.as_str(), 7),
            ("entity:a/~", "p/~10", save.turns[1].id.as_str(), 0),
            ("entity:a/~b", "p/~1", "initial", 7),
            ("variables", "p/~1", save.turns[1].id.as_str(), 0),
        ] {
            let row = arr(&rows)
                .iter()
                .find(|r| r["entity"] == id && r["name"] == name)
                .unwrap();
            assert_eq!(row["source"], source);
            assert_eq!(row["schema_version"], version);
        }
        Ok(())
    }

    #[test]
    fn legacy_move_and_inactive_batches_preserve_sources() -> Result<()> {
        let mut save = Save::new(&json!({"card":"test"}), &json!({"name":"test"}))?;
        let mut first = Turn::new("user", "one".into());
        first.patch = json!([{"op":"add","path":"/entities","value":{
            "a":{"type":"npc","components":{"p":{"x":1,"y":2},"q":{}}}
        }}]);
        let mut second = Turn::new("user", "two".into());
        second.script = json!([{"op":"move","from":"/entities/a/components/p/x","path":"/x"}]);
        save.turns.extend([first, second]);
        let path = "/entities/a/components/p/y";
        for n in 2..5 {
            save.turns.push(Turn::new("user", n.to_string()));
            save.write_variables(
                "plugin",
                &json!({"patch":[{"op":"replace","path":path,"value":n}]}),
            )?;
            let t = &mut save.turns[n];
            match n {
                2 => t.hidden = true,
                3 => {
                    t.choices.push("other".into());
                    t.selected = 1;
                }
                _ => t.writes[0].reason = "rejected".into(),
            }
        }
        save.turns.push(Turn::new("user", "correct".into()));
        save.write_variables(
            "user",
            &json!({"action":"ec_correct","path":path,"value":9}),
        )?;
        save.write_variables("user", &json!({"action":"ec_undo"}))?;
        save.write_variables(
            "plugin",
            &json!({"patch":[{"op":"test","path":path,"value":2}]}),
        )?;
        let sources = Sources::new(&save);
        assert_eq!(sources.get("/entities/a/components/p"), save.turns[1].id);
        assert_eq!(sources.get("/entities/a/components/q"), save.turns[0].id);
        assert_eq!(sources.get("/x"), save.turns[1].id);
        Ok(())
    }
}

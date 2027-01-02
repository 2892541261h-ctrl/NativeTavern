//! Component schemas constrain the materialized state, regardless of patch granularity.
use crate::{arr, s, Result, V};

fn integer(value: &V) -> Option<i128> {
    value
        .as_i64()
        .map(i128::from)
        .or_else(|| value.as_u64().map(i128::from))
}

// Preserve the full JSON integer range, including counters greater than 2^53.
fn difference(a: &V, b: &V) -> f64 {
    match (integer(a), integer(b)) {
        (Some(x), Some(y)) => (x - y) as f64,
        _ => a.as_f64().unwrap() - b.as_f64().unwrap(),
    }
}

fn accepts(rule: &V, value: &V) -> bool {
    match s(rule, "type") {
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "integer" | "number" => {
            value.is_number()
                && (rule["type"] == "number" || integer(value).is_some())
                && rule.get("min").is_none_or(|lo| difference(value, lo) >= 0.)
                && rule.get("max").is_none_or(|hi| difference(value, hi) <= 0.)
        }
        _ => false,
    }
}

fn valid_rule(rule: &V) -> bool {
    let kind = s(rule, "type");
    let numeric = matches!(kind, "number" | "integer");
    if !matches!(
        kind,
        "string" | "boolean" | "number" | "integer" | "object" | "array"
    ) || ["locked", "optional"]
        .iter()
        .any(|key| rule.get(*key).is_some_and(|v| !v.is_boolean()))
        || ["min", "max", "max_delta"]
            .iter()
            .any(|key| rule.get(*key).is_some_and(|v| !numeric || !v.is_number()))
        || rule["max_delta"].as_f64().is_some_and(|d| d < 0.)
        || (rule["min"].is_number()
            && rule["max"].is_number()
            && difference(&rule["max"], &rule["min"]) < 0.)
    {
        return false;
    }
    if rule.get("policy").is_some() {
        match s(rule, "policy") {
            "locked" | "mutable" => (),
            "append" if kind == "array" => (),
            "increment" if numeric => (),
            _ => return false,
        }
    }
    if let Some(visibility) = rule.get("visibility") {
        if !visibility.is_array()
            || arr(visibility)
                .iter()
                .any(|actor| actor.as_str().is_none_or(|a| a.trim().is_empty()))
        {
            return false;
        }
    }
    rule.get("enum")
        .is_none_or(|list| !arr(list).is_empty() && arr(list).iter().all(|v| accepts(rule, v)))
}

pub fn validate(schemas: &V, vars: &V) -> Result<()> {
    let definitions = schemas.as_object().ok_or("组件 Schema 必须是对象")?;
    if !vars.is_object() {
        return Err("变量必须是对象".into());
    }
    // Legacy saves use arbitrary variables, including scalar components.
    if definitions.is_empty() {
        return Ok(());
    }
    for (component, schema) in definitions {
        if component.trim().is_empty() || schema["version"].as_u64().unwrap_or(0) == 0 {
            return Err(format!("组件 {component} 需要名称和正整数版本号").into());
        }
        let fields = schema["fields"]
            .as_object()
            .ok_or("组件 fields 必须是对象")?;
        for (field, rule) in fields {
            if field.trim().is_empty() || !valid_rule(rule) {
                return Err(format!("字段定义无效：{component}.{field}").into());
            }
        }
    }
    let Some(entities) = vars.get("entities") else {
        return Ok(());
    };
    for (id, entity) in entities.as_object().ok_or("entities 必须是对象")? {
        if id.trim().is_empty() || s(entity, "type").trim().is_empty() {
            return Err(format!("实体 {id} 需要 ID 和类型").into());
        }
        for (component, data) in entity["components"]
            .as_object()
            .ok_or("实体 components 必须是对象")?
        {
            let Some(schema) = definitions.get(component) else {
                continue;
            };
            let rules = schema["fields"].as_object().unwrap();
            let values = data
                .as_object()
                .ok_or_else(|| format!("组件 {id}.{component} 必须是对象"))?;
            if let Some(field) = values.keys().find(|k| !rules.contains_key(*k)) {
                return Err(format!("未声明的字段：{id}.{component}.{field}").into());
            }
            for (field, rule) in rules {
                let valid = match values.get(field) {
                    None => rule["optional"] == true,
                    Some(v) => {
                        accepts(rule, v)
                            && rule.get("enum").is_none_or(|list| arr(list).contains(v))
                    }
                };
                if !valid {
                    return Err(format!("字段缺失或不符合 Schema：{id}.{component}.{field}").into());
                }
            }
        }
    }
    Ok(())
}

pub fn check(schemas: &V, before: &V, after: &V, source: &str) -> Result<()> {
    validate(schemas, after)?;
    if source == "user" || schemas.as_object().unwrap().is_empty() {
        return Ok(());
    }
    let Some(entities) = before["entities"].as_object() else {
        return Ok(());
    };
    for (id, old) in entities {
        let new = &after["entities"][id];
        if new.is_null() || old["type"] != new["type"] {
            return Err(format!("不能删除实体或修改实体类型：{id}").into());
        }
        let Some(components) = old["components"].as_object() else {
            continue;
        };
        for (name, data) in components {
            let next = new["components"]
                .get(name)
                .ok_or_else(|| format!("不能删除组件：{id}.{name}"))?;
            let Some(rules) = schemas[name]["fields"].as_object() else {
                continue;
            };
            for (field, rule) in rules {
                let Some(previous) = data.get(field) else {
                    continue;
                };
                let value = &next[field];
                if previous == value {
                    continue;
                }
                let path = format!("{id}.{name}.{field}");
                if rule["locked"] == true || rule["policy"] == "locked" {
                    return Err(format!("字段已锁定：{path}").into());
                }
                if previous.is_array()
                    && !value
                        .as_array()
                        .is_some_and(|a| a.starts_with(arr(previous)))
                {
                    return Err(format!("列表只能追加：{path}").into());
                }
                if rule["policy"] == "increment" || rule.get("max_delta").is_some() {
                    if !previous.is_number() || !value.is_number() {
                        return Err(format!("不能移除受限数值：{path}").into());
                    }
                    let delta = difference(value, previous);
                    if (rule["policy"] == "increment" && delta < 0.)
                        || rule["max_delta"]
                            .as_f64()
                            .is_some_and(|max| delta.abs() > max)
                    {
                        return Err(format!("数值变化超限：{path}").into());
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn visible(schemas: &V, vars: &V, actor: &str) -> V {
    let mut out = vars.clone();
    if let Some(entities) = out.get_mut("entities").and_then(V::as_object_mut) {
        for entity in entities.values_mut() {
            let Some(components) = entity.get_mut("components").and_then(V::as_object_mut) else {
                continue;
            };
            for (name, data) in components {
                let Some(fields) = schemas[name]["fields"].as_object() else {
                    continue;
                };
                if let Some(values) = data.as_object_mut() {
                    values.retain(|key, _| {
                        fields.get(key).is_some_and(|rule| {
                            rule.get("visibility")
                                .is_none_or(|list| arr(list).iter().any(|a| a == "*" || a == actor))
                        })
                    });
                }
            }
        }
    }
    out
}

pub fn version(schemas: &V, path: &str) -> u64 {
    let mut parts = path.split('/');
    match (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) {
        (Some(""), Some("entities"), Some(_), Some("components"), Some(name)) => {
            let component = name.replace("~1", "/").replace("~0", "~");
            schemas[component]["version"].as_u64().unwrap_or(0)
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> (V, V) {
        let schemas = json!({"profile":{"version":2,"fields":{
            "origin":{"type":"string","locked":true,"optional":true,"visibility":["player","ally"]},
            "location":{"type":"string","enum":["port","city"],"visibility":["*"]},
            "trust":{"type":"integer","min":0,"max":100,"max_delta":5},
            "items":{"type":"array","optional":true},
            "xp":{"type":"number","policy":"increment","visibility":[]}
        }}});
        let vars = json!({"entities":{"a":{"type":"npc","components":{"profile":{
            "origin":"sea","location":"port","trust":50,"items":[{"id":1}],"xp":10
        }}}}});
        (schemas, vars)
    }

    #[test]
    fn enforces_rules_after_parent_replacements() {
        let (schemas, before) = sample();
        let mut after = before.clone();
        let entity = &mut after["entities"]["a"];
        let profile = &mut entity["components"]["profile"];
        profile["location"] = json!("city");
        profile["trust"] = json!(45);
        profile["items"] = json!([{"id":1},"key"]);
        profile["xp"] = json!(11);
        check(&schemas, &before, &after, "ai").unwrap();
        for (key, value) in [
            ("origin", json!("land")),
            ("trust", json!(56)),
            ("xp", json!(9)),
            ("items", json!([{"id":2},"key"])),
            ("items", json!([])),
        ] {
            let mut next = after.clone();
            next["entities"]["a"]["components"]["profile"][key] = value;
            for source in ["ai", "plugin", "command"] {
                assert!(
                    check(&schemas, &before, &next, source).is_err(),
                    "{key} {source}"
                );
            }
            check(&schemas, &before, &next, "user").unwrap();
        }
        for (path, key) in [
            ("", "entities"),
            ("/entities", "a"),
            ("/entities/a/components", "profile"),
            ("/entities/a/components/profile", "origin"),
            ("/entities/a/components/profile", "items"),
        ] {
            let mut next = before.clone();
            next.pointer_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(key);
            assert!(check(&schemas, &before, &next, "plugin").is_err(), "{key}");
        }
        after["entities"]["a"]["type"] = json!("place");
        assert!(check(&schemas, &before, &after, "ai").is_err());
    }

    #[test]
    fn validates_definitions_before_instances_and_user_values() {
        let (schemas, before) = sample();
        for bad in [
            json!({"type":"text"}),
            json!({"type":"string","locked":"true"}),
            json!({"type":"number","min":2,"max":1}),
            json!({"type":"string","enum":[1]}),
            json!({"type":"number","max_delta":-1}),
            json!({"type":"boolean","policy":"append"}),
            json!({"type":"string","visibility":"*"}),
            json!({"type":"object","policy":"typo"}),
        ] {
            assert!(validate(&json!({"c":{"version":1,"fields":{"a":bad}}}), &json!({})).is_err());
        }
        assert!(validate(&json!({"c":{"version":0,"fields":{}}}), &json!({})).is_err());
        for (key, value) in [
            ("extra", json!(true)),
            ("location", json!("sea")),
            ("trust", json!(101)),
            ("trust", json!(1.5)),
            ("origin", V::Null),
        ] {
            let mut next = before.clone();
            next["entities"]["a"]["components"]["profile"][key] = value;
            assert!(check(&schemas, &before, &next, "user").is_err(), "{key}");
        }
    }

    #[test]
    fn visibility_is_actor_specific() {
        let (schemas, vars) = sample();
        for actor in ["player", "ally", "stranger"] {
            let view = visible(&schemas, &vars, actor);
            let fields = &view["entities"]["a"]["components"]["profile"];
            assert_eq!(fields.get("origin").is_some(), actor != "stranger");
            assert!(fields.get("xp").is_none());
            assert_eq!(fields["location"], "port");
            assert_eq!(fields["trust"], 50);
        }
        assert_eq!(vars["entities"]["a"]["components"]["profile"]["xp"], 10);
    }

    #[test]
    fn pointer_versions_and_untyped_legacy_variables() {
        let schemas = json!({"a/~1":{"version":7,"fields":{}}});
        assert_eq!(version(&schemas, "/entities/a~1b/components/a~1~01/f"), 7);
        assert_eq!(version(&schemas, "/entities/a/components/b"), 0);
        assert_eq!(version(&schemas, "/other/a/components/a~1~01"), 0);
        let vars = json!({"entities":{"ship":{"type":"boat","components":{"location":"port"}}}});
        check(&json!({}), &vars, &json!({}), "command").unwrap();
        assert_eq!(visible(&json!({}), &vars, "player"), vars);
    }
}

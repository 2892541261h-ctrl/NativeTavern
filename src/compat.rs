use crate::*;
use std::hash::{DefaultHasher, Hash, Hasher};

pub fn preset(c: &Connection, save: &Save) -> Result<V> {
    let mut p = db::get(c, &save.preset, "preset")?;
    let mut rules = vec![];
    if let Some(id) = save.compat["regex"].as_str().filter(|x| !x.is_empty()) {
        let r = db::get(c, id, "regex")?;
        if let Some(items) = r["items"].as_array() {
            rules.extend(items.clone())
        } else if r.is_object() && r.get("findRegex").or(r.get("find")).is_some() {
            rules.push(r)
        }
    }
    if save.compat["embedded"] == true {
        let card = db::get(c, &save.card, "card")?;
        rules.extend_from_slice(arr(&import::data(&card)["extensions"]["regex_scripts"]));
    }
    rules.extend_from_slice(arr(&p["regex"]));
    rules.extend_from_slice(arr(&p["extensions"]["regex_scripts"]));
    p["regex"] = json!(rules);
    if let Some(id) = save.compat["macro"].as_str().filter(|x| !x.is_empty()) {
        let m = db::get(c, id, "macro")?;
        let mut vars = p["variables"].as_object().cloned().unwrap_or_default();
        if let Some(map) = m["macros"].as_object().or(m.as_object()) {
            for (k, v) in map {
                if v.is_string() && k != "name" {
                    vars.insert(k.clone(), v.clone());
                }
            }
        }
        for row in arr(&m["items"]) {
            if let Some(k) = row["name"].as_str() {
                vars.insert(k.into(), row["value"].clone());
            }
        }
        p["variables"] = V::Object(vars);
    }
    Ok(p)
}
pub fn macros(text: &str, vars: &V, seed: &str) -> Result<String> {
    let pat = regex::Regex::new(r"\{\{\s*([\w.]+)(?:::(.*?))?\s*\}\}")?;
    let mut out = String::new();
    let mut pos = 0;
    for cap in pat.captures_iter(text) {
        let m = cap.get(0).unwrap();
        out.push_str(&text[pos..m.start()]);
        let key = &cap[1];
        let arg = cap.get(2).map_or("", |x| x.as_str().trim());
        let mut hash = DefaultHasher::new();
        (seed, m.start(), arg).hash(&mut hash);
        let val = match key {
            "random" | "pick" => {
                let opts: Vec<_> = arg.split("::").collect();
                opts[hash.finish() as usize % opts.len()].trim().to_owned()
            }
            "roll" => {
                let (count, sides) = arg.split_once('d').unwrap_or(("1", arg));
                let n = count.parse::<u64>().unwrap_or(1).clamp(1, 100);
                let sides = sides.parse::<u64>().unwrap_or(6).clamp(1, 100000);
                (0..n)
                    .map(|i| {
                        i.hash(&mut hash);
                        1 + hash.finish() % sides
                    })
                    .sum::<u64>()
                    .to_string()
            }
            "newline" => "\n".into(),
            "space" => " ".into(),
            "noop" => String::new(),
            _ => {
                let path = if key == "getvar" || key == "getglobalvar" {
                    arg
                } else {
                    key
                };
                let v = path.split('.').fold(vars, |obj, k| &obj[k]);
                if v.is_null() {
                    if key == "getvar" || key == "getglobalvar" {
                        String::new()
                    } else {
                        m.as_str().into()
                    }
                } else {
                    v.as_str().map_or_else(|| v.to_string(), str::to_owned)
                }
            }
        };
        out.push_str(&val);
        pos = m.end();
        if out.len() > 262144 {
            return Err("宏输出过长".into());
        }
    }
    out.push_str(&text[pos..]);
    Ok(out)
}
pub fn command(save: &mut Save, line: &str) -> Result<String> {
    if line.len() > 16384 || line.split('|').count() > 64 {
        return Err("命令过长".into());
    }
    let mut vars = schema::visible(&save.schemas, &save.world()?.variables, "player");
    let mut pipe = String::new();
    let mut patch = vec![];
    for part in line.split('|') {
        let (cmd, arg) = part.trim().split_once(' ').unwrap_or((part.trim(), ""));
        let arg = macros(&arg.replace("{{pipe}}", &pipe), &vars, &save.id)?;
        match cmd {
            "/echo" | "/pass" | "/input" | "/send" => pipe = arg,
            "/getvar" => {
                pipe = vars[arg.trim()]
                    .as_str()
                    .map_or_else(|| vars[arg.trim()].to_string(), str::to_owned)
            }
            "/setvar" | "/addvar" | "/incvar" | "/decvar" => {
                let (key, value) = arg.trim().split_once(' ').unwrap_or((arg.trim(), ""));
                let key = key.strip_prefix("key=").unwrap_or(key);
                if key.is_empty() {
                    return Err("需要变量名".into());
                }
                let value = if value.is_empty() { &pipe } else { value };
                let next = if cmd == "/setvar" {
                    serde_json::from_str(value).unwrap_or_else(|_| json!(value))
                } else {
                    let step = match cmd {
                        "/incvar" => 1,
                        "/decvar" => -1,
                        _ => value.parse::<i64>()?,
                    };
                    json!(vars[key].as_i64().unwrap_or_default().saturating_add(step))
                };
                pipe = next
                    .as_str()
                    .map_or_else(|| next.to_string(), str::to_owned);
                vars[key] = next.clone();
                patch.push(
                    json!({"op":"add","path":format!("/{}",variables::escape(key)),"value":next}),
                );
            }
            _ => return Err(format!("尚不支持命令 {cmd}").into()),
        }
    }
    if !patch.is_empty() {
        save.write_variables("command", &json!({"patch":patch}))?
    }
    Ok(pipe)
}

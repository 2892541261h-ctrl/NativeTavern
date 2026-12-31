//! Deliberately bounded EJS subset. Templates cannot evaluate native code.
use crate::*;
use regex::Regex;
use std::collections::BTreeMap;

fn lookup<'a>(vars: &'a V, path: &str) -> &'a V {
    let mut v = vars;
    for k in path.trim().trim_start_matches("variables.").split('.') {
        v = if v.is_array() {
            v.get(k.parse::<usize>().unwrap_or(usize::MAX))
                .unwrap_or(&V::Null)
        } else {
            &v[k]
        };
    }
    v
}
fn show(v: &V) -> String {
    match v {
        V::Null => String::new(),
        V::String(x) => x.clone(),
        _ => v.to_string(),
    }
}
fn truth(v: &V) -> bool {
    match v {
        V::Null => false,
        V::Bool(b) => *b,
        V::Number(n) => n.as_f64() != Some(0.0),
        V::String(x) => !x.is_empty(),
        _ => true,
    }
}
fn render_inner(input: &str, vars: &V, depth: usize, steps: &mut usize) -> Result<String> {
    if depth > 12 {
        return Err("模板嵌套过深".into());
    }
    let mut rest = input;
    let mut out = String::new();
    while let Some((head, tail)) = rest.split_once("<%") {
        *steps += 1;
        if *steps > 2048 {
            return Err("模板过于复杂".into());
        }
        out.push_str(head);
        let (op, after) = tail.split_once("%>").ok_or("模板未闭合")?;
        rest = after;
        let op = op.trim();
        if let Some(key) = op.strip_prefix('=').or_else(|| op.strip_prefix('-')) {
            out.push_str(&show(lookup(vars, key)));
        } else if op.starts_with("if") || op.starts_with("for") {
            let (_, arg) = op.split_once('(').ok_or("缺少 (")?;
            let (arg, _) = arg.rsplit_once(')').ok_or("缺少 )")?;
            let mut level = 1;
            let mut cursor = rest;
            let mut otherwise = None;
            let (body, alt) = loop {
                let (before, after) = cursor.split_once("<%").ok_or("缺少模板结束标签")?;
                let pos = rest.len() - cursor.len() + before.len();
                let (tag, remaining) = after.split_once("%>").ok_or("模板未闭合")?;
                let tag = tag.trim();
                if tag.starts_with("if") || tag.starts_with("for") {
                    level += 1
                }
                if tag.starts_with('}') {
                    if tag.contains("else") {
                        if level == 1 {
                            otherwise = Some((pos, rest.len() - remaining.len()))
                        }
                    } else {
                        level -= 1
                    }
                }
                cursor = remaining;
                if level == 0 {
                    let block = if let Some((a, b)) = otherwise {
                        (&rest[..a], &rest[b..pos])
                    } else {
                        (&rest[..pos], "")
                    };
                    rest = remaining;
                    break block;
                }
            };
            if op.starts_with("if") {
                let cond = arg.trim();
                let yes = truth(lookup(vars, cond.trim_start_matches('!'))) ^ cond.starts_with('!');
                out.push_str(&render_inner(
                    if yes { body } else { alt },
                    vars,
                    depth + 1,
                    steps,
                )?);
            } else {
                let (var, list) = arg.split_once(" of ").ok_or("仅支持 for of")?;
                let name = var.split_whitespace().last().ok_or("缺少变量")?;
                let mut local = vars.clone();
                let values = arr(lookup(vars, list));
                if values.len() > 128 {
                    return Err("模板循环超过 128 次".into());
                }
                for item in values {
                    *steps += 1;
                    if *steps > 2048 {
                        return Err("模板过于复杂".into());
                    }
                    local[name] = item.clone();
                    out.push_str(&render_inner(body, &local, depth + 1, steps)?);
                    if out.len() > 262144 {
                        return Err("模板输出过长".into());
                    }
                }
            }
        } else {
            return Err("不支持的 EJS 指令".into());
        }
        if out.len() > 262144 {
            return Err("模板输出过长".into());
        }
    }
    out.push_str(rest);
    if out.len() > 262144 {
        return Err("模板输出过长".into());
    }
    Ok(out)
}
pub fn render(input: &str, vars: &V) -> Result<String> {
    let out = render_inner(input, vars, 0, &mut 0)?;
    let pattern = Regex::new(r"\{\{\s*([\w.]+)\s*\}\}")?;
    let mut result = String::new();
    let mut offset = 0;
    for cap in pattern.captures_iter(&out) {
        let m = cap.get(0).unwrap();
        result.push_str(&out[offset..m.start()]);
        let v = lookup(vars, &cap[1]);
        if v.is_null() {
            result.push_str(m.as_str())
        } else {
            result.push_str(&show(v))
        }
        offset = m.end();
        if result.len() > 262144 {
            return Err("变量展开过长".into());
        }
    }
    result.push_str(&out[offset..]);
    Ok(result)
}
pub fn transform(preset: &V, stage: &str, input: &str) -> Result<String> {
    let mut text = input.to_string();
    for rule in arr(&preset["regex"])
        .iter()
        .filter(|r| s(r, "stage") == stage && r["enabled"] != false)
    {
        let re = Regex::new(&nonempty(rule, "find")?)?;
        let mut next = String::new();
        let mut end = 0;
        for c in re.captures_iter(&text) {
            let m = c.get(0).unwrap();
            next.push_str(&text[end..m.start()]);
            c.expand(s(rule, "replace"), &mut next);
            end = m.end();
            if next.len() > 262144 {
                return Err("正则输出过长".into());
            }
        }
        next.push_str(&text[end..]);
        text = next;
    }
    Ok(text)
}

pub fn modules(p: &V, mut parts: BTreeMap<String, String>) -> Vec<V> {
    if p["modules"].is_array() {
        return arr(&p["modules"]).to_vec();
    }
    let mut out = vec![];
    let orders = arr(&p["prompt_order"]);
    let order = orders.last().map(|v| arr(&v["order"])).unwrap_or_default();
    let prompts = arr(&p["prompts"]);
    for item in if order.is_empty() { prompts } else { order } {
        let id = s(item, "identifier");
        let Some(src) = prompts.iter().find(|x| s(x, "identifier") == id) else {
            continue;
        };
        let key = match id {
            "charDescription" => "character",
            "personaDescription" => "persona",
            "worldInfoBefore" | "worldInfoAfter" => "lore",
            "chatHistory" => "history",
            _ => id,
        };
        if item["enabled"] == false || src["enabled"] == false {
            parts.remove(key);
            continue;
        }
        if parts.remove(key).is_some() || !s(src, "content").is_empty() {
            out.push(json!({"key":key,"role":src["role"],"text":src["content"],"depth":src["injection_depth"]}));
        }
    }
    for key in [
        "rules",
        "character",
        "persona",
        "lore",
        "world",
        "memory",
        "history",
        "post",
    ] {
        if parts.contains_key(key) {
            out.push(json!({"key":key}))
        }
    }
    out
}

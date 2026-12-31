use crate::*;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

fn field<'a>(e: &'a V, k: &str) -> &'a V {
    if e[k].is_null() {
        &e["extensions"][k]
    } else {
        &e[k]
    }
}
fn num(e: &V, k: &str, default: u64) -> u64 {
    field(e, k).as_u64().unwrap_or(default)
}
fn keys<'a>(e: &'a V, name: &str, alias: &str) -> &'a [V] {
    if e[name].is_array() {
        arr(&e[name])
    } else {
        arr(&e[alias])
    }
}
fn matches(e: &V, k: &str, text: &str) -> bool {
    if k.is_empty() {
        return false;
    }
    let sensitive = field(e, "case_sensitive") == true || field(e, "caseSensitive") == true;
    let pattern = k
        .strip_prefix('/')
        .and_then(|v| v.rsplit_once('/'))
        .or_else(|| {
            (field(e, "use_regex") == true).then_some((k, if sensitive { "" } else { "i" }))
        });
    if let Some((pat, flags)) = pattern {
        return js::eval("(()=>{const [pat,flags,text]=JSON.parse(inputJSON);return String(new RegExp(pat,flags).test(text))})()",json!([pat,flags,text])).is_ok_and(|v|v=="true");
    }
    if field(e, "matchWholeWords") == true || field(e, "match_whole_words") == true {
        return regex::RegexBuilder::new(&format!(r"\b{}\b", regex::escape(k)))
            .case_insensitive(!sensitive)
            .build()
            .is_ok_and(|re| re.is_match(text));
    }
    if sensitive {
        text.contains(k)
    } else {
        text.to_lowercase().contains(&k.to_lowercase())
    }
}
#[cfg(test)]
pub fn select(save: &Save, books: [&V; 2], budget: usize) -> Vec<V> {
    evaluate(save, books, budget, &object(), &object())
        .unwrap()
        .0
}
pub fn evaluate(
    save: &Save,
    books: [&V; 2],
    budget: usize,
    p: &V,
    vars: &V,
) -> Result<(Vec<V>, Vec<V>)> {
    let counter = tokens::Counter::for_preset(p);
    let mut trace = vec![];
    let mut rejected = BTreeMap::new();
    let mut invalid = BTreeSet::new();
    let history: Vec<_> = save.turns.iter().filter(|t| !t.hidden).collect();
    let rounds: Vec<_> = history.iter().filter(|t| t.role == "assistant").collect();
    let mut entries = vec![];
    for (prefix, b) in books.iter().enumerate() {
        let collection = &b["entries"];
        let list: Vec<_> = if let Some(o) = collection.as_object() {
            o.values().collect()
        } else {
            arr(collection).iter().collect()
        };
        for (index, e) in list.into_iter().enumerate() {
            if e["disable"] == true || e["enabled"] == false {
                continue;
            }
            let id = format!(
                "{prefix}:{}",
                e["id"]
                    .as_i64()
                    .or(e["uid"].as_i64())
                    .unwrap_or(index as i64)
            );
            entries.push((id, e, *b));
        }
    }
    entries.sort_by_key(|(_, e, _)| {
        std::cmp::Reverse(num(
            e,
            "priority",
            num(e, "order", num(e, "insertion_order", 100)),
        ))
    });
    let mut selected = BTreeSet::new();
    let mut groups = BTreeSet::new();
    let mut recursive = String::new();
    let mut left = budget;
    let mut result = vec![];
    let mut timers = BTreeMap::new();
    for (n, t) in rounds.iter().enumerate() {
        for id in &t.hits {
            timers.insert(id.clone(), rounds.len() - n);
        }
    }
    let passes = p["recursion_limit"].as_u64().unwrap_or(8).clamp(1, 32);
    for pass in 0..passes {
        let before = selected.len();
        for (id, e, book) in &entries {
            let group = field(e, "group").as_str().unwrap_or("");
            if selected.contains(id) || invalid.contains(id) {
                continue;
            }
            if !group.is_empty() && group.split(',').any(|g| groups.contains(g.trim())) {
                rejected.insert(id, "互斥组已有条目");
                continue;
            }
            if rounds.len() < num(e, "delay", 0) as usize {
                rejected.insert(id, "延迟未满");
                continue;
            }
            if (pass > 0
                && (book["recursive_scanning"] == false
                    || field(e, "excludeRecursion") == true
                    || field(e, "exclude_recursion") == true))
                || (pass == 0
                    && (field(e, "delayUntilRecursion") == true
                        || field(e, "delay_until_recursion") == true))
            {
                rejected.entry(id).or_insert("递归限制");
                continue;
            }
            let age = timers.get(id).copied().unwrap_or(usize::MAX) as u64;
            let sticky = age <= num(e, "sticky", 0);
            if !sticky && age <= num(e, "sticky", 0).saturating_add(num(e, "cooldown", 0)) {
                rejected.insert(id, "冷却中");
                continue;
            }
            let depth = num(
                e,
                "scanDepth",
                num(e, "scan_depth", num(book, "scan_depth", 4)),
            )
            .min(1000) as usize;
            let mut text = history
                .iter()
                .rev()
                .take(depth)
                .map(|t| t.spoken())
                .collect::<Vec<_>>()
                .join("\n");
            if pass > 0 {
                text.push_str(&recursive)
            }
            let reason = if sticky {
                "持续"
            } else if e["constant"] == true {
                "常驻"
            } else {
                let Some(k) = keys(e, "keys", "key")
                    .iter()
                    .filter_map(V::as_str)
                    .find(|k| matches(e, k, &text))
                else {
                    rejected.insert(id, "主关键词未命中");
                    continue;
                };
                let secondary = keys(e, "secondary_keys", "keysecondary");
                if e["selective"] == true && !secondary.is_empty() {
                    let hits = secondary
                        .iter()
                        .filter_map(V::as_str)
                        .filter(|k| matches(e, k, &text))
                        .count();
                    let ok = match num(e, "selectiveLogic", num(e, "selective_logic", 0)) {
                        1 => hits < secondary.len(),
                        2 => hits == 0,
                        3 => hits == secondary.len(),
                        _ => hits > 0,
                    };
                    if !ok {
                        rejected.insert(id, "副关键词逻辑未满足");
                        continue;
                    }
                }
                k
            };
            let mut hasher = DefaultHasher::new();
            (&save.id, id, rounds.len()).hash(&mut hasher);
            let roll = hasher.finish() % 100;
            if !sticky
                && field(e, "useProbability") != false
                && field(e, "use_probability") != false
                && roll >= num(e, "probability", 100)
            {
                rejected.insert(id, "概率未命中");
                continue;
            }
            let Ok(rendered) = template::render(s(e, "content"), vars) else {
                invalid.insert(id);
                rejected.insert(id, "条目模板不受支持或超出限制，已跳过");
                continue;
            };
            let content = js::apply(p, "lore", "lore", 0, &rendered)?;
            let len = counter.count(&content);
            if len == 0 || len > left {
                rejected.insert(id, "内容为空或超出预算");
                continue;
            }
            left -= len;
            if !group.is_empty() {
                groups.extend(group.split(',').map(|g| g.trim().to_owned()));
            }
            selected.insert(id.clone());
            if field(e, "preventRecursion") != true && field(e, "prevent_recursion") != true {
                recursive.push('\n');
                recursive.push_str(&content)
            }
            result.push(
                json!({"id":id,"reason":reason,"content":content,"depth":num(e,"depth",0),"position":if e["extensions"]["position"].is_null(){&e["position"]}else{&e["extensions"]["position"]},"role":field(e,"role"),"cost":len,
                "roll":roll,"sticky":sticky,"pass":pass}),
            );
        }
        if before == selected.len() {
            break;
        }
    }
    for (id, why) in rejected {
        if !selected.contains(id) {
            trace.push(json!({"id":id,"reason":why}))
        }
    }
    Ok((result, trace))
}

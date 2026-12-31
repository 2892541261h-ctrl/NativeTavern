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
    if field(e, "use_regex") == true || k.starts_with('/') && k[1..].contains('/') {
        let (pat, insensitive) =
            if let Some((p, flags)) = k.strip_prefix('/').and_then(|p| p.rsplit_once('/')) {
                (p, flags.contains('i'))
            } else {
                (k, e["case_sensitive"] != true)
            };
        return regex::RegexBuilder::new(pat)
            .case_insensitive(insensitive)
            .size_limit(1 << 20)
            .build()
            .is_ok_and(|re| re.is_match(text));
    }
    if e["case_sensitive"] == true {
        text.contains(k)
    } else {
        text.to_lowercase().contains(&k.to_lowercase())
    }
}
pub fn select(save: &Save, books: [&V; 2], budget: usize) -> Vec<V> {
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
    for pass in 0..8 {
        let before = selected.len();
        for (id, e, book) in &entries {
            let group = field(e, "group").as_str().unwrap_or("");
            if selected.contains(id)
                || (!group.is_empty() && groups.contains(group))
                || rounds.len() < num(e, "delay", 0) as usize
            {
                continue;
            }
            if pass > 0 && (book["recursive_scanning"] == false || e["excludeRecursion"] == true) {
                continue;
            }
            let age = timers.get(id).copied().unwrap_or(usize::MAX) as u64;
            let sticky = age <= num(e, "sticky", 0);
            if !sticky && age <= num(e, "sticky", 0).saturating_add(num(e, "cooldown", 0)) {
                continue;
            }
            let depth = num(e, "scan_depth", num(book, "scan_depth", 4)).min(1000) as usize;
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
                    continue;
                };
                let secondary = keys(e, "secondary_keys", "keysecondary");
                if e["selective"] == true
                    && !secondary.is_empty()
                    && !secondary
                        .iter()
                        .filter_map(V::as_str)
                        .any(|k| matches(e, k, &text))
                {
                    continue;
                }
                k
            };
            let mut hasher = DefaultHasher::new();
            (&save.id, id, rounds.len()).hash(&mut hasher);
            let roll = hasher.finish() % 100;
            if !sticky && field(e, "useProbability") != false && roll >= num(e, "probability", 100)
            {
                continue;
            }
            let content = s(e, "content");
            let len = content.chars().count();
            if len == 0 || len > left {
                continue;
            }
            left -= len;
            if !group.is_empty() {
                groups.insert(group.to_owned());
            }
            selected.insert(id.clone());
            if e["preventRecursion"] != true {
                recursive.push('\n');
                recursive.push_str(content)
            }
            result.push(
                json!({"id":id,"reason":reason,"content":content,"depth":num(e,"depth",0),
                "roll":roll,"sticky":sticky,"pass":pass}),
            );
        }
        if before == selected.len() {
            break;
        }
    }
    result
}

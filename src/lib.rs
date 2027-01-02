//! NativeTavern application service. All public calls return JSON envelopes.
use rusqlite::Connection;
use serde_json::{json, Value as V};
use state::*;
use std::sync::{Arc, Mutex};
mod compat;
mod db;
mod ec;
#[cfg(test)]
mod ec_tests;
mod exchange;
mod import;
mod js;
mod ledger;
mod lore;
mod migrate;
mod model;
mod prompt;
mod schema;
mod state;
mod template;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod ui_tests;
mod tokens;
mod variables;
pub mod vector;
uniffi::setup_scaffolding!();

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
fn s<'a>(v: &'a V, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn arr(v: &V) -> &[V] {
    v.as_array().map(|a| a.as_slice()).unwrap_or_default()
}
fn answer(result: Result<V>) -> String {
    match result {
        Ok(value) => json!({"ok":value}),
        Err(e) => json!({"error":e.to_string()}),
    }
    .to_string()
}

#[uniffi::export(callback_interface)]
pub trait Listener: Send + Sync {
    fn token(&self, piece: String);
}

struct InFlight {
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
}

#[derive(uniffi::Object)]
pub struct Tavern {
    store: Mutex<std::result::Result<Connection, String>>,
    active: Mutex<Option<InFlight>>,
}
#[uniffi::export]
impl Tavern {
    #[uniffi::constructor]
    pub fn new(path: String) -> Arc<Self> {
        Arc::new(Self {
            store: Mutex::new(db::open(&path).map_err(|e| e.to_string())),
            active: Mutex::new(None),
        })
    }
    pub fn call(&self, input: String) -> String {
        answer((|| {
            let a: V = serde_json::from_str(&input)?;
            self.transaction(|c| dispatch(c, &a))
        })())
    }
    pub fn stop(&self) {
        if let Ok(mut active) = self.active.lock() {
            if let Some(tx) = active.as_mut().and_then(|a| a.cancel.take()) {
                let _ = tx.send(());
            }
        }
    }
    pub fn generate(
        &self,
        input: String,
        secret: String,
        embedding_secret: String,
        listener: Box<dyn Listener>,
    ) -> String {
        answer((|| {
            let a: V = serde_json::from_str(&input)?;
            self.run(&a, &secret, &embedding_secret, &|p| {
                listener.token(p.into())
            })
        })())
    }
}
impl Tavern {
    fn transaction<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut guard = self.store.lock().map_err(|_| "数据库锁异常")?;
        let c = guard.as_mut().map_err(|x| x.clone())?;
        let tx = c.transaction()?;
        match f(&tx) {
            Ok(result) => {
                tx.commit()?;
                Ok(result)
            }
            Err(e) => {
                tx.rollback()?;
                if let Some(denial) = e.downcast_ref::<variables::Denied>() {
                    ledger::reject(c, denial)?;
                }
                Err(e)
            }
        }
    }
    async fn semantic_scores(
        &self,
        save_id: &str,
        config: &V,
        secret: &str,
        semantic: &V,
    ) -> Result<std::collections::BTreeMap<String, f32>> {
        use vector::{Embed, Index};
        let query = s(semantic, "query");
        let mut documents = std::collections::BTreeMap::new();
        for document in arr(&semantic["documents"]) {
            let id = s(document, "id");
            let text = s(document, "text");
            if !id.is_empty() && !text.is_empty() {
                documents.insert(id.to_owned(), text.to_owned());
            }
        }
        if query.is_empty() || documents.is_empty() {
            return Ok(std::collections::BTreeMap::new());
        }
        let endpoint = s(config, "url");
        let model = if endpoint == "mock" {
            "mock-64".to_owned()
        } else {
            nonempty(config, "model")?
        };
        let endpoint_tag = crc32fast::hash(endpoint.as_bytes());
        let key = format!("{model}|{endpoint_tag:08x}");
        let (cached, missing) = self.transaction(|c| {
            let index = vector::SqliteIndex::new(c, key.clone());
            index.prune(save_id, &documents)?;
            let mut cached = std::collections::BTreeMap::new();
            let mut missing = vec![];
            for (id, text) in &documents {
                if let Some(vector) = index.cached(save_id, id, text) {
                    cached.insert(id.clone(), vector);
                } else {
                    missing.push((id.clone(), text.clone()));
                }
            }
            Ok((cached, missing))
        })?;
        let mut input = Vec::with_capacity(missing.len() + 1);
        input.push(query.to_owned());
        input.extend(missing.iter().map(|(_, text)| text.clone()));
        let vectors = if endpoint == "mock" {
            vector::Mock::default().embed_many(&input).await?
        } else {
            vector::OpenAiEmbeddings::new(endpoint, model.clone(), secret)
                .embed_many(&input)
                .await?
        };
        if vectors.len() != input.len() {
            return Err("向量响应数量不匹配".into());
        }
        let query_vector = vectors[0].clone();
        let mut updates = missing
            .into_iter()
            .zip(vectors.into_iter().skip(1))
            .map(|((id, text), vector)| (id, text, vector))
            .collect::<Vec<_>>();
        let mismatched = cached
            .iter()
            .filter(|(_, vector)| vector.len() != query_vector.len())
            .filter_map(|(id, _)| documents.get(id).map(|text| (id.clone(), text.clone())))
            .collect::<Vec<_>>();
        if !mismatched.is_empty() {
            let input = mismatched
                .iter()
                .map(|(_, text)| text.clone())
                .collect::<Vec<_>>();
            let vectors = if endpoint == "mock" {
                vector::Mock::default().embed_many(&input).await?
            } else {
                vector::OpenAiEmbeddings::new(endpoint, model.clone(), secret)
                    .embed_many(&input)
                    .await?
            };
            if vectors.len() != mismatched.len() {
                return Err("向量响应数量不匹配".into());
            }
            updates.extend(
                mismatched
                    .into_iter()
                    .zip(vectors)
                    .map(|((id, text), vector)| (id, text, vector)),
            );
        }
        self.transaction(|c| {
            let mut index = vector::SqliteIndex::new(c, key);
            for (id, text, vector) in updates {
                index.put(save_id, &id, &text, vector)?;
            }
            Ok(index
                .search(save_id, &query_vector, documents.len())
                .into_iter()
                .collect())
        })
    }
    fn run(&self, a: &V, secret: &str, embedding_secret: &str, emit: &dyn Fn(&str)) -> Result<V> {
        let mode = s(a, "action");
        let simulation = mode == "simulate";
        let (mut save, preset, config, body, hits, slot, context, embedding_config, semantic) =
            self.transaction(|c| {
                let mut save = checked(c, a)?;
                let preset = compat::preset(c, &save)?;
                let mut config = connection(c, s(a, "connection"))?;
                if mode == "regenerate" && config["url"] == "mock" {
                    config["alternative"] = json!(true);
                }
                let mut slot = None;
                let mut context = save.clone();
                match mode {
                    "simulate" => {
                        let i = save.pending().ok_or("无需推演")?;
                        slot = Some(i);
                        save.capture_reply(i)?;
                        context = save.clone();
                        context.turns.truncate(i + 1);
                    }
                    "send" | "regenerate" | "continue" => {
                        if save.pending().is_some() {
                            return Err("请先推演或跳过".into());
                        }
                        if mode == "send" {
                            let text =
                                template::transform(&preset, "input", &nonempty(a, "text")?)?;
                            if text.trim().is_empty() {
                                return Err("消息为空".into());
                            }
                            save.turns.push(Turn::new("user", text));
                            context = save.clone();
                        } else {
                            let i = save.turns.len().checked_sub(1).ok_or("没有可用回复")?;
                            let t = &save.turns[i];
                            if t.hidden || t.role != "assistant" {
                                return Err("最后一条必须为可见角色回复".into());
                            }
                            slot = Some(i);
                            if mode == "regenerate" {
                                context.turns.pop();
                            }
                        }
                    }
                    _ => return Err("未知生成方式".into()),
                }
                let (mut body, hits) = if simulation {
                    let last = context.turns.pop().ok_or("缺少回复")?;
                    let hits = trigger_ids(&prompt::preview(c, &context)?);
                    context.turns.push(last);
                    (prompt::simulation(c, &context)?, hits)
                } else {
                    let preview = prompt::preview(c, &context)?;
                    (preview["request"].clone(), trigger_ids(&preview))
                };
                if mode == "continue" {
                    body["messages"]
                        .as_array_mut()
                        .ok_or("上下文异常")?
                        .push(json!({"role":"user","content":"从最后一句自然续写，不要重复。"}));
                }
                let settings = db::get(c, "settings", "settings")?;
                let embedding_config = if !simulation && settings["semantic_memory"] == true {
                    let id = s(&settings, "embedding");
                    (!id.is_empty()).then(|| connection(c, id)).transpose()?
                } else {
                    None
                };
                let semantic = if embedding_config.is_some() {
                    prompt::semantic_context(c, &context)?
                } else {
                    V::Null
                };
                Ok((
                    save,
                    preset,
                    config,
                    body,
                    hits,
                    slot,
                    context,
                    embedding_config,
                    semantic,
                ))
            })?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        {
            let mut active = self.active.lock().map_err(|_| "运行锁异常")?;
            if active.is_some() {
                return Err("已有进行中的请求".into());
            }
            *active = Some(InFlight { cancel: Some(tx) });
        }
        let mut visible = VisibleReply::default();
        let mut retrieval_warning = false;
        let result = rt.block_on(async {
            let mut publish = |piece: &str| visible.push(piece, emit);
            tokio::select! {
                biased;
                _=rx=>Err("已停止生成".into()),
                r=async {
                    let mut body = body;
                    if let Some(embedding_config) = embedding_config {
                        match self.semantic_scores(
                            &save.id,
                            &embedding_config,
                            embedding_secret,
                            &semantic,
                        ).await {
                            Ok(scores) if !scores.is_empty() => {
                                let preview = self.transaction(|c| {
                                    let _ = checked(c, a)?;
                                    prompt::preview_with_vectors(c, &context, &scores)
                                })?;
                                body = preview["request"].clone();
                                if mode == "continue" {
                                    body["messages"]
                                        .as_array_mut()
                                        .ok_or("上下文异常")?
                                        .push(json!({"role":"user","content":"从最后一句自然续写，不要重复。"}));
                                }
                            }
                            Ok(_) => {}
                            Err(_) => retrieval_warning = true,
                        }
                    }
                    model::complete(&config,secret,body,simulation,&mut publish).await
                }=>r
            }
        });
        let mut active = self.active.lock().map_err(|_| "运行锁异常")?;
        if active.take().and_then(|a| a.cancel).is_none() {
            return Err("已停止生成".into());
        }
        drop(active);
        let raw = result?;
        visible.finish(emit);
        if simulation {
            let i = slot.ok_or("缺少待推演消息")?;
            let trimmed = raw
                .trim()
                .trim_start_matches("\x60\x60\x60json")
                .trim_end_matches("\x60\x60\x60")
                .trim();
            let d: Delta = serde_json::from_str(trimmed)?;
            save.set_simulation(i, d)?;
            save.turns[i].hits = hits;
        } else {
            let mut text = template::transform(&preset, "output", &raw)?;
            if text.trim().is_empty() {
                return Err("模型回复为空".into());
            }
            if let Some(i) = slot {
                save.turns[i].reset_derived();
                let t = &mut save.turns[i];
                if mode == "continue" {
                    text = format!("{}{text}", t.text())
                }
                t.choices.push(text);
                t.select(t.choices.len() - 1);
            } else {
                save.turns.push(Turn::new("assistant", text))
            }
            let t = save.turns.last_mut().ok_or("缺少回复")?;
            t.hits = hits;
            save.capture_reply(save.turns.len() - 1)?;
        }
        let mut result = self.transaction(|c| {
            db::persist(c, &mut save, mode)?;
            view(c, &save)
        })?;
        if retrieval_warning {
            result["retrieval_warning"] = json!("语义检索连接失败，已回退到全文检索");
        }
        Ok(result)
    }
}
fn connection(c: &Connection, id: &str) -> Result<V> {
    if id.is_empty() || id == "mock" {
        Ok(json!({"url":"mock","model":"mock","name":"本地演示"}))
    } else {
        db::get(c, id, "connection")
    }
}
fn trigger_ids(preview: &V) -> Vec<String> {
    arr(&preview["lore"])
        .iter()
        .filter(|e| e["sticky"] != true)
        .map(|e| s(e, "id").to_owned())
        .collect()
}
fn checked(c: &Connection, a: &V) -> Result<Save> {
    let save = db::load(c, &nonempty(a, "id")?)?;
    if a["revision"].as_i64() != Some(save.revision) {
        return Err("存档已变更，请重新打开".into());
    }
    Ok(save)
}
fn view(c: &Connection, save: &Save) -> Result<V> {
    let w = save.world()?;
    let preset = compat::preset(c, save)?;
    let mut displays = vec![];
    let mut display_error = String::new();
    let mut depth = save.turns.iter().filter(|t| !t.hidden).count();
    for turn in &save.turns {
        if !turn.hidden {
            depth -= 1;
        }
        if !display_error.is_empty() || turn.hidden {
            displays.push(turn.spoken());
            continue;
        }
        displays.push(
            js::apply(&preset, "display", &turn.role, depth, &turn.spoken()).unwrap_or_else(
                |err| {
                    display_error = format!("显示正则已暂停，保留消息正文。{err}");
                    turn.spoken()
                },
            ),
        );
    }
    let known: std::collections::BTreeMap<_, _> = w
        .facts
        .iter()
        .filter(|(_, (_, f))| f.visible("player"))
        .collect();
    let panel = schema::visible(&save.schemas, &w.variables, "player");
    let warning = save
        .turns
        .iter()
        .rev()
        .find(|t| !t.hidden)
        .and_then(|t| {
            t.writes
                .iter()
                .find(|b| b.variant_id == t.variant() && !b.reason.is_empty())
        })
        .map(|b| format!("变量操作已拒绝。{}", b.reason))
        .unwrap_or_default();
    Ok(
        json!({"save":save,"pending":save.pending(),"world":w,"player":known,"display":displays,"display_error":display_error,
        "panel_variables":panel,"ec_locks":w.locks,"ec_can_undo":!save.corrections()?.is_empty(),"ec_warning":warning}),
    )
}
fn dispatch(c: &Connection, a: &V) -> Result<V> {
    let action = s(a, "action");
    if matches!(action, "ec_correct" | "ec_undo" | "script") && !s(a, "request_id").is_empty() {
        let id = nonempty(a, "id")?;
        if let Some(old) = ledger::duplicate(c, &id, s(a, "request_id"))? {
            let same = match action {
                "ec_correct" => {
                    old.source == "user"
                        && old.undo.is_empty()
                        && old.patch[0]["path"] == a["path"]
                        && old.patch[0]["value"] == a["value"]
                        && old.lock == (a["lock"] == true)
                }
                "ec_undo" => !old.undo.is_empty(),
                _ => old.source == "plugin" && old.patch == a["patch"],
            };
            if !same {
                return Err("重复的请求编号与原操作不一致".into());
            }
            if !old.reason.is_empty() {
                return Err(format!("变量操作已拒绝。{}", old.reason).into());
            }
            return view(c, &db::load(c, &id)?);
        }
    }
    match action {
        "ec_history" => ledger::history(c, &checked(c, a)?),
        "list" => db::list(c, false),
        "inspect" | "import" => exchange::receive(c, a),
        "export" => exchange::export(c, a),
        "components" => ec::components(c, &checked(c, a)?.id),
        "search" => db::search(c, s(a, "text")),
        "search_all" => db::search_all(c, s(a, "text")),
        "backup" if a["as_json"] == true => Ok(V::String(db::list(c, true)?.to_string())),
        "backup" => db::list(c, true),
        "inspect_backup" | "restore" => {
            // Keep the file intact across the Android bridge. JSONObject would
            // otherwise parse large unsigned integers as floating-point values.
            let parsed;
            let backup = if let Some(raw) = a["backup"].as_str() {
                if raw.len() > 64 * 1024 * 1024 {
                    return Err("备份超过 64 MiB".into());
                }
                parsed = serde_json::from_str(raw.trim_start_matches('\u{feff}'))?;
                &parsed
            } else {
                &a["backup"]
            };
            if action == "inspect_backup" {
                db::inspect_backup(backup)
            } else {
                db::restore(c, backup)
            }
        }
        "put" => db::put(c, a),
        "create" => {
            let card = db::get(c, &nonempty(a, "card")?, "card")?;
            nonempty(import::data(&card), "name")?;
            let mut save = Save::new(a, import::data(&card))?;
            db::persist(c, &mut save, action)?;
            view(c, &save)
        }
        "open" => view(c, &db::load(c, &nonempty(a, "id")?)?),
        "command" => {
            let mut save = checked(c, a)?;
            let command = js::apply(
                &compat::preset(c, &save)?,
                "command",
                "command",
                0,
                &nonempty(a, "text")?,
            )?;
            let draft = compat::command(&mut save, &command)?;
            db::persist(c, &mut save, "command")?;
            let mut result = view(c, &save)?;
            result["draft"] = json!(draft);
            Ok(result)
        }
        "history" => db::history(c, &nonempty(a, "id")?),
        "preview" => {
            let mut save = checked(c, a)?;
            if !s(a, "text").trim().is_empty() {
                let preset = compat::preset(c, &save)?;
                save.turns.push(Turn::new(
                    "user",
                    template::transform(&preset, "input", s(a, "text"))?,
                ));
            }
            let mut preview = prompt::preview(c, &save)?;
            preview["request"]["model"] = connection(c, s(a, "connection"))?["model"].clone();
            Ok(preview)
        }
        _ => {
            let mut save = checked(c, a)?;
            match action {
                "branch" => save = save.fork(save.position(a)?),
                "rollback" => {
                    let mut old =
                        db::replay(c, &save.id, a["target"].as_i64().ok_or("需要历史版本")?)?;
                    old.revision = save.revision;
                    save = old;
                }
                _ => {
                    if !save.modify(a)? {
                        return view(c, &save);
                    }
                }
            }
            db::persist(c, &mut save, action)?;
            view(c, &save)
        }
    }
}

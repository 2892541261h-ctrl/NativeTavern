//! NativeTavern application service. All public calls return JSON envelopes.
use rusqlite::Connection;
use serde_json::{json, Value as V};
use state::*;
use std::sync::{Arc, Mutex};
mod compat;
mod db;
mod ec;
mod exchange;
mod import;
mod js;
mod lore;
mod migrate;
mod model;
mod prompt;
mod state;
mod template;
#[cfg(test)]
mod tests;
mod tokens;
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
    pub fn generate(&self, input: String, secret: String, listener: Box<dyn Listener>) -> String {
        answer((|| {
            let a: V = serde_json::from_str(&input)?;
            self.run(&a, &secret, &|p| listener.token(p.into()))
        })())
    }
}
impl Tavern {
    fn transaction<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let mut guard = self.store.lock().map_err(|_| "数据库锁异常")?;
        let c = guard.as_mut().map_err(|x| x.clone())?;
        let tx = c.transaction()?;
        let result = f(&tx)?;
        tx.commit()?;
        Ok(result)
    }
    fn run(&self, a: &V, secret: &str, emit: &dyn Fn(&str)) -> Result<V> {
        let mode = s(a, "action");
        let simulation = mode == "simulate";
        let (mut save, preset, config, body, hits, slot) = self.transaction(|c| {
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
                    context.turns.truncate(i + 1);
                }
                "send" | "regenerate" | "continue" => {
                    if save.pending().is_some() {
                        return Err("请先推演或跳过".into());
                    }
                    if mode == "send" {
                        let text = template::transform(&preset, "input", &nonempty(a, "text")?)?;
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
                let mut last = last;
                last.patch = extract_patch(last.text())?.1;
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
            Ok((save, preset, config, body, hits, slot))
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
        let result = rt.block_on(async {
            tokio::select! {
                biased;
                _=rx=>Err("已停止生成".into()),
                r=model::complete(&config,secret,body,simulation,emit)=>r
            }
        });
        let mut active = self.active.lock().map_err(|_| "运行锁异常")?;
        if active.take().and_then(|a| a.cancel).is_none() {
            return Err("已停止生成".into());
        }
        drop(active);
        let raw = result?;
        if simulation {
            let i = slot.ok_or("缺少待推演消息")?;
            let trimmed = raw
                .trim()
                .trim_start_matches("\x60\x60\x60json")
                .trim_end_matches("\x60\x60\x60")
                .trim();
            let d: Delta = serde_json::from_str(trimmed)?;
            d.validate(&save.managed)?;
            let t = &mut save.turns[i];
            t.delta = Some(d);
            t.hits = hits;
            t.patch = extract_patch(t.text())?.1;
        } else {
            let mut text = template::transform(&preset, "output", &raw)?;
            if text.trim().is_empty() {
                return Err("模型回复为空".into());
            }
            if let Some(i) = slot {
                save.invalidate(i);
                let t = &mut save.turns[i];
                if mode == "continue" {
                    text = format!("{}{text}", t.text())
                }
                t.selected = t.choices.len();
                t.choices.push(text);
            } else {
                save.turns.push(Turn::new("assistant", text))
            }
            let t = save.turns.last_mut().ok_or("缺少回复")?;
            t.hits = hits;
            t.patch = extract_patch(t.text())?.1;
        }
        self.transaction(|c| {
            db::persist(c, &mut save, mode)?;
            view(c, &save)
        })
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
    Ok(
        json!({"save":save,"pending":save.pending(),"world":w,"player":known,"display":displays,"display_error":display_error}),
    )
}
fn dispatch(c: &Connection, a: &V) -> Result<V> {
    let action = s(a, "action");
    match action {
        "list" => db::list(c, false),
        "inspect" | "import" => exchange::receive(c, a),
        "export" => exchange::export(c, a),
        "components" => ec::components(c, &checked(c, a)?.id),
        "search" => db::search(c, s(a, "text")),
        "backup" => db::list(c, true),
        "restore" => db::restore(c, &a["backup"]),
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
                _ => save.modify(a)?,
            }
            db::persist(c, &mut save, action)?;
            view(c, &save)
        }
    }
}

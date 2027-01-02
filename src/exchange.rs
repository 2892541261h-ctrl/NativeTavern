use crate::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, OptionalExtension};
use std::io::{Cursor, Read, Write};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

fn decode(bytes: &[u8]) -> Result<V> {
    Ok(serde_json::from_str(
        std::str::from_utf8(bytes)?.trim_start_matches('\u{feff}'),
    )?)
}
fn charx(raw: &[u8]) -> Result<V> {
    let mut zip = ZipArchive::new(Cursor::new(raw))?;
    if zip.len() > 1024 {
        return Err("CHARX 资源过多".into());
    }
    let mut found = None;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        total = total.saturating_add(file.size());
        if file.enclosed_name().is_none() || total > 128 * 1024 * 1024 {
            return Err("CHARX 路径或资源大小无效".into());
        }
        if file.name() == "card.json" {
            if found.is_some() {
                return Err("CHARX 重复 card.json".into());
            }
            let mut buf = vec![];
            file.take(8 * 1024 * 1024 + 1).read_to_end(&mut buf)?;
            if buf.len() > 8 * 1024 * 1024 {
                return Err("card.json 过大".into());
            }
            found = Some(decode(&buf)?);
        }
    }
    found.ok_or_else(|| "CHARX 缺少 card.json".into())
}
fn jsonl(raw: &[u8]) -> Result<V> {
    let mut lines = vec![];
    for line in std::str::from_utf8(raw)?
        .trim_start_matches('\u{feff}')
        .lines()
        .filter(|x| !x.trim().is_empty())
    {
        let row: V = serde_json::from_str(line)?;
        if !row.is_object() || (!lines.is_empty() && !row["mes"].is_string()) {
            return Err("JSONL 消息格式错误".into());
        }
        lines.push(row);
    }
    if !lines.iter().any(|x| x["mes"].is_string()) {
        return Err("没有可导入的消息".into());
    }
    Ok(json!({"name":lines[0]["character_name"].as_str().unwrap_or("历史对话"),"lines":lines}))
}
fn convert(kind: &str, raw: &[u8]) -> Result<(V, &'static str)> {
    if !matches!(
        kind,
        "card" | "book" | "preset" | "persona" | "macro" | "regex" | "script" | "quick" | "chat"
    ) {
        return Err("不允许归档此类型".into());
    }
    let (mut body, format) = if kind == "chat" {
        (jsonl(raw)?, "jsonl")
    } else if kind == "card" && raw.starts_with(b"PK\x03\x04") {
        (charx(raw)?, "charx")
    } else if kind == "card" && raw.starts_with(b"\x89PNG") {
        (import::png_card(&STANDARD.encode(raw))?, "png")
    } else if kind == "script"
        && !matches!(
            raw.iter().find(|x| !x.is_ascii_whitespace()),
            Some(b'{') | Some(b'[')
        )
    {
        (
            json!({"name":"前端脚本","content":std::str::from_utf8(raw)?}),
            "js",
        )
    } else {
        (decode(raw)?, "json")
    };
    if body.is_array() && matches!(kind, "regex" | "quick" | "script" | "macro") {
        body = json!({"items":body});
    }
    Ok((body, format))
}
fn report(kind: &str, body: &V, format: &str, warnings: &V) -> V {
    let d = import::data(body);
    let ext = &d["extensions"];
    let mut notes = arr(warnings).to_vec();
    if kind == "card" {
        notes.push(json!(match s(body, "spec") {
            "chara_card_v3" => "V3 角色卡",
            "chara_card_v2" => "V2 角色卡",
            _ => "V1 或通用角色卡",
        }));
        let native = &ext["native_tavern"];
        if let Some(schemas) = native.get("schemas") {
            let vars = native.get("variables").cloned().unwrap_or_else(object);
            match schema::validate(schemas, &vars) {
                Ok(()) => notes.push(json!(format!(
                    "EC 组件规则 {} 项，实体 {} 个",
                    schemas.as_object().map_or(0, |m| m.len()),
                    vars["entities"].as_object().map_or(0, |m| m.len())
                ))),
                Err(e) => notes.push(json!(format!("EC 规则或初值无效，请在新建存档前修正。{e}"))),
            }
        }
        let entries = &d["character_book"]["entries"];
        notes.push(json!(format!(
            "内嵌世界书 {} 条",
            entries.as_object().map_or(arr(entries).len(), |x| x.len())
        )));
        let rules = arr(&ext["regex_scripts"]);
        if !rules.is_empty() {
            let enabled = rules.iter().filter(|r| r["disabled"] != true && r["enabled"] != false).count();
            notes.push(json!(format!(
                "内嵌正则 {} 条：{} 条开启、{} 条关闭。新故事默认加载；旧故事保留原选择",
                rules.len(), enabled, rules.len() - enabled
            )))
        }
        for r in rules {
            if js::validate(r).is_err() {
                notes.push(json!(format!("不支持的正则 {}", s(r, "scriptName"))))
            }
        }
        if ext.get("tavern_helper").is_some() || ext.get("TavernHelper").is_some() {
            notes.push(json!(
                "检测到酒馆助手。仅支持白名单接口，外部模块和宿主 DOM 不可用"
            ))
        }
    }
    if matches!(kind, "card" | "book") {
        let entries = if kind == "card" {
            &d["character_book"]["entries"]
        } else {
            &body["entries"]
        };
        let rows: Vec<_> = if let Some(map) = entries.as_object() {
            map.values().collect()
        } else {
            arr(entries).iter().collect()
        };
        let mut unsupported = vec![];
        for (n, row) in rows.iter().enumerate() {
            let content = s(row, "content");
            if content.contains("<%") && template::render(content, &object()).is_err() {
                unsupported.push((n + 1).to_string());
            }
        }
        if !unsupported.is_empty() {
            notes.push(json!(format!(
                "世界书中有 {} 条模板未通过空变量预检，运行时解析失败将跳过。前 10 个条目序号为 {}",
                unsupported.len(),
                unsupported
                    .into_iter()
                    .take(10)
                    .collect::<Vec<_>>()
                    .join("、")
            )));
        }
    }
    if format == "charx" {
        notes.push(json!("已归档资源包，资源随 CHARX 导出，不自动加载外部资源"))
    }
    if matches!(kind, "regex" | "quick" | "macro" | "script") {
        notes.push(json!("导入后默认停用，需为存档单独选择"))
    }
    if kind == "chat" {
        notes.push(json!(
            "仅迁移文本、隐藏状态与候选。旧扩展状态保留于原文件，不自动推演"
        ))
    }
    if kind == "quick" {
        let rows = arr(&body["qrList"]);
        let mut unknown = std::collections::BTreeSet::new();
        for row in rows.iter().chain(arr(&body["items"])) {
            let line = row["message"].as_str().unwrap_or_else(|| s(row, "mes"));
            if line.starts_with('/') {
                for cmd in line
                    .split('|')
                    .filter_map(|part| part.split_whitespace().next())
                {
                    if !matches!(
                        cmd,
                        "/setvar"
                            | "/getvar"
                            | "/addvar"
                            | "/incvar"
                            | "/decvar"
                            | "/input"
                            | "/send"
                            | "/echo"
                            | "/pass"
                    ) {
                        unknown.insert(cmd);
                    }
                }
            }
        }
        for cmd in unknown {
            notes.push(json!(format!("未适配命令 {cmd}，该回复无法完整执行")));
        }
        notes.push(json!("仅手动执行，/send 只填写草稿"));
    }
    if kind == "script" {
        notes.push(json!(
            "仅支持面板白名单 API，不支持后台任务、外部模块及宿主 DOM"
        ));
    }
    let text = d.to_string();
    for (marker, msg) in [
        ("<%", "EJS 仅支持受限条件、循环和输出"),
        ("{{", "宏仅支持已列出的内置和自定义名称"),
        (
            "<script",
            "前端仅在授权沙盒内运行，无外部资源或完整酒馆 DOM",
        ),
        ("UpdateVariable", "MVU 仅支持 JSON Patch 更新"),
        ("import ", "不支持直接加载外部模块"),
        ("SillyTavern.", "仅支持部分上下文 API"),
        ("qrList", "快速回复需手动点击，不执行自动触发器"),
    ] {
        if text.contains(marker) {
            notes.push(json!(msg))
        }
    }
    if let Some(map) = ext.as_object() {
        for name in map.keys().filter(|k| {
            !matches!(
                k.as_str(),
                "native_tavern" | "regex_scripts" | "tavern_helper" | "TavernHelper"
            )
        }) {
            notes.push(json!(format!("仅保留扩展字段 {name}，未适配")));
        }
    }
    json!(notes)
}
pub fn receive(c: &Connection, a: &V) -> Result<V> {
    let raw = STANDARD.decode(nonempty(a, "bytes")?)?;
    if raw.len() > 64 * 1024 * 1024 {
        return Err("文件超过 64 MiB".into());
    }
    let kind = nonempty(a, "kind")?;
    let (body, format) = convert(&kind, &raw)?;
    let req = json!({"kind":kind,"body":body});
    let (_, warnings) = import::parse(&req)?;
    let notes = report(&kind, &body, format, &warnings);
    if s(a, "action") == "inspect" {
        return Ok(json!({"report":notes,"format":format,"name":s(import::data(&body),"name")}));
    }
    let mut result = db::put(c, &req)?;
    let id = nonempty(&result, "id")?;
    c.execute(
        "INSERT INTO originals VALUES(?,?,?,?)",
        params![id, format, raw, notes.to_string()],
    )?;
    result["report"] = notes;
    if kind == "chat" {
        let card = nonempty(a, "card")?;
        let data = db::get(c, &card, "card")?;
        nonempty(import::data(&data), "name")?;
        let mut save = Save::new(
            &json!({"card":card,"name":body["name"]}),
            import::data(&data),
        )?;
        save.turns.clear();
        for row in arr(&body["lines"]).iter().filter(|x| x["mes"].is_string()) {
            let mut t = Turn::new(
                if row["is_user"] == true {
                    "user"
                } else {
                    "assistant"
                },
                s(row, "mes").to_owned(),
            );
            if !arr(&row["swipes"]).is_empty() {
                t.choices = serde_json::from_value(row["swipes"].clone())?;
                t.selected = row["swipe_id"].as_u64().unwrap_or(0) as usize;
                if t.selected >= t.choices.len() {
                    return Err("候选回复索引无效".into());
                }
            }
            t.hidden = row["is_system"] == true || row["is_hidden"] == true;
            t.skipped = true;
            save.turns.push(t);
        }
        db::persist(c, &mut save, "import")?;
        result["session"] = json!(save.id);
    }
    Ok(result)
}
pub fn archive(c: &Connection) -> Result<V> {
    let mut q = c.prepare("SELECT id,format,bytes,report FROM originals ORDER BY id")?;
    let mut rows = q.query([])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        out.push(json!({"id":r.get::<_,String>(0)?,"format":r.get::<_,String>(1)?,"bytes":STANDARD.encode(r.get::<_,Vec<u8>>(2)?),"report":serde_json::from_str::<V>(&r.get::<_,String>(3)?)?}))
    }
    Ok(json!(out))
}
pub fn restore(c: &Connection, b: &V) -> Result<()> {
    if b.get("originals").is_some() && !b["originals"].is_array() {
        return Err("原件归档无效".into());
    }
    for row in arr(&b["originals"]) {
        let id = nonempty(row, "id")?;
        let kind: String =
            c.query_row("SELECT kind FROM library WHERE id=?", [&id], |r| r.get(0))?;
        let raw = STANDARD.decode(nonempty(row, "bytes")?)?;
        let (_, fmt) = convert(&kind, &raw)?;
        if fmt != s(row, "format") || !row["report"].is_array() {
            return Err("归档格式不一致".into());
        }
        c.execute(
            "INSERT INTO originals VALUES(?,?,?,?)",
            params![id, fmt, raw, row["report"].to_string()],
        )?;
    }
    Ok(())
}
fn png(raw: &[u8], body: &V) -> Result<Vec<u8>> {
    let mut out = raw[..8].to_vec();
    let mut rest = &raw[8..];
    while rest.len() >= 12 {
        let n = u32::from_be_bytes(rest[..4].try_into()?) as usize;
        if n > rest.len() - 12 {
            return Err("PNG 截断".into());
        }
        let k = &rest[4..8];
        let data = &rest[8..8 + n];
        if k == b"IEND" {
            let tag = if body["spec"] == "chara_card_v3" {
                "ccv3"
            } else {
                "chara"
            };
            let chunk = format!("tEXt{tag}\0{}", STANDARD.encode(serde_json::to_vec(body)?));
            out.extend_from_slice(&((chunk.len() - 4) as u32).to_be_bytes());
            out.extend_from_slice(chunk.as_bytes());
            out.extend_from_slice(&crc32fast::hash(chunk.as_bytes()).to_be_bytes());
        }
        if !(matches!(k, b"tEXt" | b"iTXt" | b"zTXt")
            && (data.starts_with(b"chara\0") || data.starts_with(b"ccv3\0")))
        {
            out.extend_from_slice(&rest[..12 + n])
        }
        rest = &rest[12 + n..];
    }
    Ok(out)
}
pub fn export(c: &Connection, a: &V) -> Result<V> {
    let id = nonempty(a, "id")?;
    let (kind, body): (String, String) =
        c.query_row("SELECT kind,body FROM library WHERE id=?", [&id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if matches!(kind.as_str(), "connection" | "settings") {
        return Err("此类型不提供单独导出".into());
    }
    let mut body: V = serde_json::from_str(&body)?;
    let orig: Option<(String, Vec<u8>)> = c
        .query_row(
            "SELECT format,bytes FROM originals WHERE id=?",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (format, raw) = orig.unwrap_or_else(|| ("json".into(), vec![]));
    if a["original"] == true {
        if raw.is_empty() {
            return Err("该资料没有保存原件".into());
        }
        return Ok(json!({"bytes":STANDARD.encode(raw),"format":format}));
    }
    if kind == "card" {
        body.as_object_mut().unwrap().remove("_avatar_png");
    }
    let bytes = match format.as_str() {
        "png" => png(&raw, &body)?,
        "charx" => {
            let mut src = ZipArchive::new(Cursor::new(&raw))?;
            let mut dst = ZipWriter::new(Cursor::new(vec![]));
            for i in 0..src.len() {
                let f = src.by_index(i)?;
                if f.name() == "card.json" {
                    dst.start_file("card.json", SimpleFileOptions::default())?;
                    dst.write_all(&serde_json::to_vec(&body)?)?
                } else {
                    dst.raw_copy_file(f)?
                }
            }
            dst.finish()?.into_inner()
        }
        "js" => s(&body, "content").as_bytes().to_vec(),
        "jsonl" => arr(&body["lines"])
            .iter()
            .map(V::to_string)
            .collect::<Vec<_>>()
            .join("\n")
            .into_bytes(),
        _ => {
            if !raw.is_empty() && decode(&raw)?.is_array() {
                body = body["items"].take()
            }
            serde_json::to_vec_pretty(&body)?
        }
    };
    Ok(json!({"bytes":STANDARD.encode(bytes),"format":format}))
}

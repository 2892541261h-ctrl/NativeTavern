use crate::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::io::Read;

pub fn png_card(input: &str) -> Result<V> {
    let bytes = STANDARD.decode(input)?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("无效 PNG".into());
    }
    let mut rest = &bytes[8..];
    let mut candidate = None;
    let mut ended = false;
    while rest.len() >= 12 {
        let len = u32::from_be_bytes(rest[..4].try_into()?) as usize;
        if len > rest.len() - 12 {
            return Err("PNG 数据截断".into());
        }
        let kind = &rest[4..8];
        let data = &rest[8..8 + len];
        let crc = u32::from_be_bytes(rest[8 + len..12 + len].try_into()?);
        if crc32fast::hash(&rest[4..8 + len]) != crc {
            return Err("PNG 校验失败".into());
        }
        rest = &rest[12 + len..];
        if kind == b"IEND" {
            ended = true;
            break;
        }
        if kind != b"tEXt" && kind != b"iTXt" && kind != b"zTXt" {
            continue;
        }
        let Some(pos) = data.iter().position(|x| *x == 0) else {
            continue;
        };
        let tag = &data[..pos];
        if tag != b"chara" && tag != b"ccv3" {
            continue;
        }
        if tag == b"chara" && candidate.is_some() {
            continue;
        }
        let mut raw = &data[pos + 1..];
        let mut compressed = kind == b"zTXt";
        if compressed {
            raw = raw.get(1..).ok_or("PNG 文本无效")?
        }
        if kind == b"iTXt" {
            compressed = raw.first() == Some(&1);
            raw = raw.get(2..).ok_or("PNG 文本无效")?;
            for _ in 0..2 {
                let p = raw.iter().position(|v| *v == 0).ok_or("PNG 文本无效")?;
                raw = &raw[p + 1..];
            }
        }
        let mut buf = vec![];
        if compressed {
            flate2::read::ZlibDecoder::new(raw)
                .take(8 * 1024 * 1024)
                .read_to_end(&mut buf)?;
            raw = &buf;
        }
        let decoded = STANDARD.decode(std::str::from_utf8(raw)?.trim())?;
        candidate = Some(serde_json::from_slice::<V>(&decoded)?);
    }
    if !ended {
        return Err("PNG 缺少结尾".into());
    }
    let mut card = candidate.ok_or("未找到 chara 或 ccv3")?;
    if !card.is_object() {
        return Err("未找到角色数据".into());
    }
    card["_avatar_png"] = json!(input);
    Ok(card)
}
pub fn data(card: &V) -> &V {
    if card["data"].is_object() {
        &card["data"]
    } else {
        card
    }
}
pub fn parse(a: &V) -> Result<(V, V)> {
    let kind = s(a, "kind");
    let mut warnings = vec![];
    let mut body = if kind == "card" && a["png"].is_string() {
        png_card(s(a, "png"))?
    } else {
        a["body"].clone()
    };
    if !body.is_object() {
        return Err("需要 JSON 对象".into());
    }
    match kind {
        "card" => {
            let d = data(&body);
            nonempty(d, "name")?;
            if !matches!(s(&body, "spec"), "chara_card_v2" | "chara_card_v3") {
                warnings.push("按通用角色格式导入")
            }
            if d["extensions"].is_object() {
                warnings.push("扩展字段已保留。第三方插件需单独适配，互动面板需另行授权")
            }
            if !d["character_book"].is_null() {
                check_book(&d["character_book"])?
            }
        }
        "regex" => {
            for r in body["items"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(std::slice::from_ref(&body))
            {
                js::validate(r)?;
            }
        }
        "quick" | "macro" | "script" | "chat" => {}
        "book" => check_book(&body)?,
        "persona" => {
            nonempty(&body, "name")?;
        }
        "preset" => {
            for rule in arr(&body["regex"]) {
                js::validate(rule)?;
            }
            if body["prompts"].is_array() {
                warnings.push("已读取常用聊天补全提示词，专用插件标记可能需要手动调整")
            }
        }
        "connection" => {
            let name = nonempty(&body, "name")?;
            let url = nonempty(&body, "url")?;
            let model = nonempty(&body, "model")?;
            if url != "mock" {
                let u = reqwest::Url::parse(&url)?;
                if u.scheme() != "https"
                    || !u.username().is_empty()
                    || u.password().is_some()
                    || u.query().is_some()
                    || u.fragment().is_some()
                    || u.host_str().is_none()
                {
                    return Err("请使用不含凭据和查询参数的 HTTPS 地址".into());
                }
            }
            body = json!({"name":name,"url":url,"model":model});
        }
        "settings" => {
            body = json!({"chat":s(&body,"chat"),"simulation":s(&body,"simulation"),
            "embedding":s(&body,"embedding"),"semantic_memory":body["semantic_memory"].as_bool().unwrap_or(false),
            "theme":s(&body,"theme"),"dynamic":body["dynamic"].as_bool().unwrap_or(false),
            "reading_font":body["reading_font"].as_str().unwrap_or("衬线"),
            "font":body["font"].as_u64().unwrap_or(16).clamp(12,28),"background":s(&body,"background")})
        }
        _ => return Err("未知资料类型".into()),
    }
    Ok((body, json!(warnings)))
}
fn check_book(book: &V) -> Result<()> {
    if !book["entries"].is_array() && !book["entries"].is_object() {
        return Err("世界书缺少 entries".into());
    }
    Ok(())
}

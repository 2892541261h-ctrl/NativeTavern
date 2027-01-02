use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::BTreeSet;
use std::io::{Cursor, Write};

#[test]
fn global_search_groups_all_visible_turns_and_documents() -> Result<()> {
    let (app, mut first) = tests::fixture();
    let mut hit_ids = vec![];
    for text in ["检索针 第一处", "检索针 第二处"] {
        let turn = Turn::new("user", text.into());
        hit_ids.push(turn.id.clone());
        first.turns.push(turn);
    }
    let mut hidden = Turn::new("user", "检索针 隐藏正文".into());
    hidden.hidden = true;
    first.turns.push(hidden);
    let mut alternate = Turn::new("user", "当前可见内容".into());
    alternate.choices.push("检索针 未选候选".into());
    first.turns.push(alternate);
    app.transaction(|c| {
        db::persist(c, &mut first, "test")?;
        let card = db::put(c, &json!({"kind":"card","body":{"name":"另一角色","description":"检索针 资料正文"}}))?;
        let second = dispatch(c, &json!({"action":"create","card":card["id"]}))?;
        let mut second: Save = serde_json::from_value(second["save"].clone())?;
        let turn = Turn::new("user", "检索针 另一故事".into());
        let second_hit = turn.id.clone();
        second.turns.push(turn);
        db::persist(c, &mut second, "test")?;
        let book = db::put(c, &json!({"kind":"book","body":{"name":"检索针 世界书","entries":[]}}))?;
        let connection = db::put(c, &json!({"kind":"connection","body":{"name":"检索针 连接","url":"mock","model":"test"}}))?;
        let result = dispatch(c, &json!({"action":"search_all","text":"检索针"}))?;
        let stories = arr(&result["stories"]);
        assert_eq!(stories.len(), 2);
        let group = stories.iter().find(|g| g["id"] == first.id).unwrap();
        let hits: BTreeSet<_> = arr(&group["hits"]).iter().map(|h| s(h, "turn")).collect();
        assert_eq!(hits, hit_ids.iter().map(String::as_str).collect());
        let group = stories.iter().find(|g| g["id"] == second.id).unwrap();
        assert_eq!(group["hits"][0]["turn"], second_hit);
        let documents = arr(&result["documents"]);
        assert!(documents.iter().any(|d| d["id"] == card["id"]));
        assert!(documents.iter().any(|d| d["id"] == book["id"]));
        assert!(!documents.iter().any(|d| d["id"] == connection["id"]));
        assert!(!result.to_string().contains("隐藏正文"));
        assert!(!result.to_string().contains("未选候选"));
        assert_eq!(arr(&dispatch(c, &json!({"action":"search_all","text":"   "}))?["stories"]).len(), 0);
        Ok(())
    })
}

#[test]
fn embedded_regex_defaults_only_for_new_saves() -> Result<()> {
    let card = json!({"name":"正则角色","first_mes":"hello"});
    let new = Save::new(&json!({"card":"card-id"}), &card)?;
    assert_eq!(new.compat["embedded"], true);
    let disabled = Save::new(&json!({"card":"card-id","compat":{"embedded":false}}), &card)?;
    assert_eq!(disabled.compat["embedded"], false);
    let mut old = serde_json::to_value(&new)?;
    old.as_object_mut().unwrap().remove("compat");
    let reopened: Save = serde_json::from_value(old)?;
    assert_ne!(reopened.compat["embedded"], true);
    Ok(())
}

#[test]
fn reading_preferences_round_trip_without_changing_existing_color_choice() -> Result<()> {
    let c = db::open(":memory:")?;
    let inserted = db::put(&c, &json!({"kind":"settings","body":{"reading_font":"系统","font":22,"dynamic":true}}))?;
    let body = db::get(&c, s(&inserted,"id"), "settings")?;
    assert_eq!(body["reading_font"], "系统");
    assert_eq!(body["font"], 22);
    assert_eq!(body["dynamic"], true);
    let (fresh, _) = import::parse(&json!({"kind":"settings","body":{}}))?;
    assert_eq!(fresh["dynamic"], false);
    assert_eq!(fresh["reading_font"], "衬线");
    Ok(())
}

#[test]
fn missing_character_stories_still_list_search_and_open() -> Result<()> {
    let (app, save) = tests::fixture();
    app.transaction(|c| {
        c.execute("DELETE FROM library WHERE id=?", [&save.card])?;
        assert!(arr(&db::list(c, false)?["saves"]).iter().any(|s| s["id"] == save.id));
        let opened = dispatch(c, &json!({"action":"open","id":save.id}))?;
        assert_eq!(opened["save"]["id"],save.id);
        assert_eq!(arr(&opened["display"]).len(),save.turns.len());
        Ok(())
    })
}

fn png_with_card(card: &V) -> Result<Vec<u8>> {
    let mut result = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [
        (b"IHDR".as_slice(), vec![0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]),
        (b"tEXt".as_slice(), format!("chara\0{}", STANDARD.encode(serde_json::to_vec(card)?)).into_bytes()),
        (b"IEND".as_slice(), vec![]),
    ] {
        result.extend_from_slice(&(data.len() as u32).to_be_bytes());
        result.extend_from_slice(kind);
        result.extend_from_slice(&data);
        let mut checked = kind.to_vec();
        checked.extend(data);
        result.extend_from_slice(&crc32fast::hash(&checked).to_be_bytes());
    }
    Ok(result)
}

#[test]
fn embedded_regex_executes_from_json_png_and_charx_without_enabling_disabled_rules() -> Result<()> {
    let data = json!({"name":"正则角色","first_mes":"displayword promptword offword",
        "extensions":{"regex_scripts":[
            {"scriptName":"显示规则","findRegex":"/displayword/g","replaceString":"已显示","placement":[2],"markdownOnly":true},
            {"scriptName":"提示词规则","findRegex":"/promptword/g","replaceString":"已入提示","placement":[2],"promptOnly":true},
            {"scriptName":"禁用规则","findRegex":"/offword/g","replaceString":"不该执行","placement":[2],"markdownOnly":true,"disabled":true}
        ],"unknown_extension":{"retained":true}}});
    let card = json!({"spec":"chara_card_v3","spec_version":"3.0","data":data});
    let mut writer = zip::ZipWriter::new(Cursor::new(vec![]));
    writer.start_file("card.json", zip::write::SimpleFileOptions::default())?;
    writer.write_all(&serde_json::to_vec(&card)?)?;
    let charx = writer.finish()?.into_inner();
    for raw in [serde_json::to_vec(&data)?, serde_json::to_vec(&card)?, png_with_card(&card)?, charx] {
        let c = db::open(":memory:")?;
        let imported = dispatch(&c, &json!({"action":"import","kind":"card","bytes":STANDARD.encode(raw)}))?;
        let id = &imported["id"];
        let current = dispatch(&c, &json!({"action":"create","card":id}))?;
        assert_eq!(current["display"][0], "已显示 promptword offword");
        let save: Save = serde_json::from_value(current["save"].clone())?;
        let preset = compat::preset(&c, &save)?;
        assert_eq!(js::apply(&preset, "context", "assistant", 0, "displayword promptword offword")?, "displayword 已入提示 offword");
        assert_eq!(arr(&preset["regex"]).len(), 3);
        assert_eq!(import::data(&db::get(&c, s(&imported, "id"), "card")?)["extensions"]["unknown_extension"]["retained"], true);
        let disabled = dispatch(&c, &json!({"action":"create","card":id,"compat":{"embedded":false}}))?;
        assert_eq!(disabled["display"][0], "displayword promptword offword");
    }
    Ok(())
}

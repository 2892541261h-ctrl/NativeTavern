use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
fn fixture() -> (Arc<Tavern>, Save) {
    let engine = Tavern::new(":memory:".into());
    let save = engine
        .transaction(|c| {
            let card: V = serde_json::from_str(include_str!("../samples/card.json"))?;
            let id = db::put(c, &json!({"kind":"card","body":card}))?;
            let view = dispatch(c, &json!({"action":"create","card":id["id"]}))?;
            Ok(serde_json::from_value::<Save>(view["save"].clone())?)
        })
        .unwrap();
    (engine, save)
}
fn key_delta() -> Delta {
    let f = json!({"text":"玩家持有铜钥匙","kind":"物品","known":["*"],"importance":10});
    serde_json::from_value(json!({"facts":{"铜钥匙":f},"memories":[f]})).unwrap()
}
#[test]
fn key_handoff_and_branch() {
    let (_, mut save) = fixture();
    let mut t = Turn::new("assistant", "给你钥匙".into());
    t.delta = Some(key_delta());
    t.choices.push("我留下钥匙".into());
    t.script = json!([{"op":"add","path":"/inventory","value":["铜钥匙"]}]);
    let id = t.id.clone();
    save.turns.push(t);
    let fork = save.fork(1);
    assert_ne!(save.id, fork.id);
    assert!(fork.world().unwrap().facts.contains_key("铜钥匙"));
    save.modify(&json!({"action":"select","turn":id,"index":1}))
        .unwrap();
    let w = save.world().unwrap();
    assert!(w.memories.is_empty() && !w.facts.contains_key("铜钥匙"));
    assert!(w.variables["inventory"].is_null());
    assert_eq!(fork.world().unwrap().variables["inventory"][0], "铜钥匙");
    assert_eq!(save.pending(), Some(1));
}
#[test]
fn bad_patch_is_atomic() {
    let mut vars = json!({"a":1});
    let ops = json!([{"op":"replace","path":"/a","value":2},{"op":"remove","path":"/bad"}]);
    assert!(patch_variables(&mut vars, &ops).is_err());
    assert_eq!(vars, json!({"a":1}));
    assert!(key_delta().validate(&["铜钥匙".to_owned()]).is_err());
}
#[test]
fn secret_never_in_character_prompt_and_old_memory_recalled() {
    let (app, mut save) = fixture();
    save.turns[0].delta = Some(key_delta());
    for _ in 0..150 {
        save.turns.push(Turn::new("user", "潮声渐起。".into()))
    }
    save.turns.push(Turn::new("user", "我的铜钥匙呢？".into()));
    app.transaction(|c| {
        db::persist(c, &mut save, "test")?;
        assert!(db::recall(c, &save.id, "钥匙")?.contains(&save.turns[0].id));
        let p = prompt::preview(c, &save)?;
        assert!(!p.to_string().contains("北岛修船"));
        assert!(p["request"].to_string().contains("玩家持有铜钥匙"));
        assert_eq!(p["sources"][0]["turn"], save.turns[0].id);
        assert!(!view(c, &save)?["player"].to_string().contains("北岛修船"));
        assert!(prompt::simulation(c, &save)?
            .to_string()
            .contains("北岛修船"));
        Ok(())
    })
    .unwrap()
}
#[test]
fn preview_lore_is_repeatable_and_read_only() {
    let (app, mut save) = fixture();
    app.transaction(|c| {
        let book: V = serde_json::from_str(include_str!("../samples/book.json"))?;
        save.book = nonempty(&db::put(c, &json!({"kind":"book","body":book}))?, "id")?;
        save.turns.push(Turn::new("user", "铜钥匙".into()));
        db::persist(c, &mut save, "edit")?;
        let before = db::list(c, true)?;
        let a = prompt::preview(c, &save)?;
        assert_eq!(arr(&a["lore"]).len(), 2);
        assert_eq!(a, prompt::preview(c, &save)?);
        assert_eq!(before, db::list(c, true)?);
        Ok(())
    })
    .unwrap()
}
#[test]
fn revision_and_replay() {
    let (app, mut save) = fixture();
    let mut stale = save.clone();
    app.transaction(|c| {
        for n in 2..15 {
            save.name = format!("版本 {n}");
            db::persist(c, &mut save, "configure")?;
        }
        assert_eq!(db::replay(c, &save.id, 12)?.name, "版本 12");
        let archive = db::list(c, true)?;
        db::restore(c, &archive)?;
        assert_eq!(db::replay(c, &save.id, 12)?.name, "版本 12");
        Ok(())
    })
    .unwrap();
    assert!(app
        .transaction(|c| db::persist(c, &mut stale, "simulate"))
        .is_err());
    assert_eq!(
        app.transaction(|c| db::load(c, &save.id)).unwrap().name,
        "版本 14"
    )
}
#[test]
fn backup_no_credentials_and_rollback_bad_restore() {
    let (app, save) = fixture();
    let backup=app.transaction(|c|{
        db::put(c,&json!({"kind":"connection","body":{"name":"remote","model":"llm","url":"https://example.org/v1","api_key":"SECRET_TEST"}}))?;
        db::list(c,true)
    }).unwrap();
    assert!(!backup.to_string().contains("SECRET_TEST"));
    let mut broken = backup.clone();
    broken["saves"][0]["card"] = json!("missing");
    assert!(app.transaction(|c| db::restore(c, &broken)).is_err());
    app.transaction(|c| {
        assert_eq!(db::list(c, true)?, backup);
        db::restore(c, &backup)?;
        assert_eq!(db::load(c, &save.id)?.name, save.name);
        Ok(())
    })
    .unwrap()
}
#[test]
fn card_png_and_unknown_fields() {
    for png in [
        include_bytes!("../tests/card.png").as_slice(),
        include_bytes!("../tests/v2.png").as_slice(),
    ] {
        let (v, _) = import::parse(&json!({"kind":"card","png":STANDARD.encode(png)})).unwrap();
        assert!(v["_avatar_png"].is_string());
        assert!(import::data(&v)["extensions"].is_object());
        assert!(!s(import::data(&v), "name").is_empty());
    }
}
#[test]
fn ejs_and_regex() {
    let vars = json!({"char":"林潮","lit":true,"items":["甲","乙"]});
    let input="{{char}}<% if (lit) { %><% for (const x of items) { %><%= x %><% } %><% } else { %>空<% } %>";
    assert_eq!(template::render(input, &vars).unwrap(), "林潮甲乙");
    let preset = json!({"regex":[{"find":"甲","replace":"乙","stage":"input"}]});
    assert_eq!(template::transform(&preset, "input", "甲").unwrap(), "乙");
    assert_eq!(template::transform(&preset, "display", "甲").unwrap(), "甲")
}
#[test]
fn offline_chat_and_simulation() {
    let (app, save) = fixture();
    let a = json!({"id":save.id,"revision":1,"action":"send","text":"钥匙"});
    let out = app.run(&a, "", &|_| {}).unwrap();
    assert_eq!(out["pending"], 2);
    let next = json!({"id":save.id,"revision":2,"action":"simulate"});
    let simulated = app.run(&next, "", &|_| {}).unwrap();
    assert!(simulated["pending"].is_null());
    assert_eq!(simulated["player"]["铜钥匙"][1]["text"], "玩家持有铜钥匙");
    assert!(app.run(&next, "", &|_| {}).is_err());
    let regen = json!({"id":save.id,"revision":3,"action":"regenerate"});
    let new = app.run(&regen, "", &|_| {}).unwrap();
    assert!(new["player"]["铜钥匙"].is_null());
    let simulated = app
        .run(
            &json!({"id":save.id,"revision":4,"action":"simulate"}),
            "",
            &|_| {},
        )
        .unwrap();
    assert!(simulated["player"]["铜钥匙"].is_null());
    let id = &simulated["save"]["turns"][2]["id"];
    let select = json!({"id":save.id,"revision":5,"action":"select","turn":id,"index":0});
    app.transaction(|c| dispatch(c, &select)).unwrap();
    let back = app
        .run(
            &json!({"id":save.id,"revision":6,"action":"simulate"}),
            "",
            &|_| {},
        )
        .unwrap();
    assert_eq!(back["player"]["铜钥匙"][1]["text"], "玩家持有铜钥匙");
}
#[test]
fn cancelled_generation_does_not_commit() {
    let (app, save) = fixture();
    let a = json!({"id":save.id,"revision":1,"action":"send","text":"停下"});
    assert!(app.run(&a, "", &|_| app.stop()).is_err());
    assert_eq!(
        app.transaction(|c| db::load(c, &save.id)).unwrap().revision,
        1
    );
}

#[test]
fn continuation_merges_variable_blocks_in_order() {
    let (visible, patch) = extract_patch(r#"甲<UpdateVariable>[{"op":"add","path":"/a","value":1}]</UpdateVariable>乙<UpdateVariable><JSONPatch>[{"op":"replace","path":"/a","value":2}]</JSONPatch></UpdateVariable>丙"#).unwrap();
    assert_eq!(visible, "甲乙丙");
    let mut variables = object();
    patch_variables(&mut variables, &patch).unwrap();
    assert_eq!(variables["a"], 2);
    assert!(extract_patch("坏数据<UpdateVariable>null</UpdateVariable>").is_err());
}

#[test]
fn interrupted_story_reopens_and_recomputes_history() -> Result<()> {
    let path = std::env::temp_dir().join(format!("nt-{}.sqlite", uid()));
    let (seed, save) = fixture();
    let archive = seed.transaction(|c| db::list(c, true))?;
    let name = path.to_string_lossy().into_owned();
    let app = Tavern::new(name.clone());
    app.transaction(|c| db::restore(c, &archive))?;
    let request = |action: &str, revision: i64| json!({"id":save.id,"revision":revision,"action":action,"text":"钥匙"});
    let sent = app.run(&request("send", 1), "", &|_| {})?;
    let turn = &sent["save"]["turns"][2]["id"];
    drop(app);
    let app = Tavern::new(name);
    assert_eq!(
        app.transaction(|c| db::load(c, &save.id))?.pending(),
        Some(2)
    );
    let mut bad = request("simulate", 2);
    bad["connection"] = json!("missing");
    assert!(app.run(&bad, "", &|_| {}).is_err());
    let before = app.run(&request("simulate", 2), "", &|_| {})?;
    assert!(!before["player"]["铜钥匙"].is_null());
    let mut edit = request("edit", 3);
    edit["turn"] = turn.clone();
    edit["text"] = json!("她把钥匙锁进抽屉。");
    let edited = app.transaction(|c| dispatch(c, &edit))?;
    assert!(edited["player"]["铜钥匙"].is_null());
    let after = app.run(&request("simulate", 4), "", &|_| {})?;
    assert!(after["player"]["铜钥匙"].is_null());
    assert!(!after["world"].to_string().contains("玩家持有铜钥匙"));
    let mut hide = request("hide", 5);
    hide["turn"] = turn.clone();
    let hidden = app.transaction(|c| dispatch(c, &hide))?;
    assert!(hidden["world"]["memories"].as_array().unwrap().is_empty());
    assert_eq!(app.transaction(|c| db::search(c, "锁进抽屉"))?, object());
    let mut rollback = request("rollback", 6);
    rollback["target"] = json!(3);
    let restored = app.transaction(|c| dispatch(c, &rollback))?;
    assert_eq!(restored["world"], before["world"]);
    drop(app);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn incomplete_archive_cannot_erase_history() -> Result<()> {
    let (app, save) = fixture();
    let original = app.transaction(|c| db::list(c, true))?;
    let mut archive = original.clone();
    archive["events"] = V::Null;
    assert!(app.transaction(|c| db::restore(c, &archive)).is_err());
    archive = original.clone();
    archive["events"][save.id.as_str()][0]["patch"][0]["value"]["name"] = json!("不同版本");
    assert!(app.transaction(|c| db::restore(c, &archive)).is_err());
    assert_eq!(app.transaction(|c| db::list(c, true))?, original);
    Ok(())
}

#[test]
fn disabled_recollections_are_not_sent_to_either_model() -> Result<()> {
    let (app, mut save) = fixture();
    let mut d = key_delta();
    d.memories[0].disabled = true;
    d.facts.get_mut("铜钥匙").unwrap().disabled = true;
    save.turns[0].delta = Some(d);
    app.transaction(|c| {
        assert!(!prompt::simulation(c, &save)?
            .to_string()
            .contains("玩家持有铜钥匙"));
        assert!(!prompt::preview(c, &save)?
            .to_string()
            .contains("玩家持有铜钥匙"));
        Ok(())
    })
}

#[test]
fn lore_timers_follow_visible_history_and_branch() {
    let (_, mut save) = fixture();
    let book = json!({"entries":[
        {"id":1,"constant":true,"sticky":2,"cooldown":1,"content":"灯塔","priority":50},
        {"id":2,"constant":true,"delay":4,"content":"夜幕降临","priority":40},
        {"id":3,"keys":["/灯塔/"],"content":"海岸","group":"地点","priority":30},
        {"id":4,"keys":["灯塔"],"content":"室内","group":"地点","priority":20}
    ]});
    let choose = |s: &Save| lore::select(s, [&V::Null, &book], 100);
    let initial = choose(&save);
    assert_eq!(initial.len(), 2);
    assert_eq!(initial[1]["content"], "海岸");
    let mut turn = Turn::new("assistant", "天渐渐黑了。".into());
    turn.hits = trigger_ids(&json!({"lore":initial}));
    save.turns.push(turn);
    for _ in 0..2 {
        let hits = choose(&save);
        assert_eq!(hits[0]["reason"], "持续");
        let mut next = Turn::new("assistant", "潮水上涨。".into());
        next.hits = trigger_ids(&json!({"lore":hits}));
        assert!(!next.hits.contains(&"1:1".to_owned()));
        save.turns.push(next);
    }
    let cooled = choose(&save);
    assert_eq!(cooled.len(), 1);
    assert_eq!(cooled[0]["content"], "夜幕降临");
    assert_eq!(choose(&save.fork(2))[0]["reason"], "持续");
    save.turns.push(Turn::new("assistant", "清晨。".into()));
    assert_eq!(choose(&save)[0]["reason"], "常驻");
    save.turns.last_mut().unwrap().hidden = true;
    assert_eq!(choose(&save), cooled);
}

#[test]
fn full_archive_round_trip_preserves_settings_and_story() -> Result<()> {
    let (app, mut save) = fixture();
    let archive = app.transaction(|c| {
        let put = |kind: &str, body: V| -> Result<String> {
            nonempty(&db::put(c, &json!({"kind":kind,"body":body}))?, "id")
        };
        save.book = put("book",serde_json::from_str(include_str!("../samples/book.json"))?)?;
        save.preset = put("preset",serde_json::from_str(include_str!("../samples/preset.json"))?)?;
        save.persona = put("persona",serde_json::from_str(include_str!("../samples/persona.json"))?)?;
        let chat = put("connection",json!({"name":"聊天","model":"first","url":"https://example.org/v1","key":"NEVER_EXPORT"}))?;
        let sim = put("connection",json!({"name":"推演","model":"second","url":"https://example.com/v1"}))?;
        put("settings",json!({"chat":chat,"simulation":sim,"font":18,"theme":"深色"}))?;
        let mut last = Turn::new("assistant","保管好钥匙。".into());
        last.delta = Some(key_delta());
        last.script = json!([{"op":"replace","path":"/灯火","value":0}]);
        save.turns.push(last);
        db::persist(c,&mut save,"simulate")?;
        let mut fork = save.fork(1);
        db::persist(c,&mut fork,"branch")?;
        db::list(c,true)
    })?;
    assert!(!archive.to_string().contains("NEVER_EXPORT"));
    let fresh = Tavern::new(":memory:".to_string());
    fresh.transaction(|c| {
        db::restore(c, &archive)?;
        assert_eq!(db::list(c, true)?, archive);
        let world = db::load(c, &save.id)?.world()?;
        assert_eq!(world.variables["灯火"], 0);
        assert_eq!(world.memories[0].0, save.turns[1].id);
        assert_eq!(world.facts["铜钥匙"].1.text, "玩家持有铜钥匙");
        Ok(())
    })
}

use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
pub(super) fn fixture() -> (Arc<Tavern>, Save) {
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
    let out = app.run(&a, "", "", &|_| {}).unwrap();
    assert_eq!(out["pending"], 2);
    let next = json!({"id":save.id,"revision":2,"action":"simulate"});
    let simulated = app.run(&next, "", "", &|_| {}).unwrap();
    assert!(simulated["pending"].is_null());
    assert_eq!(simulated["player"]["铜钥匙"][1]["text"], "玩家持有铜钥匙");
    assert!(app.run(&next, "", "", &|_| {}).is_err());
    let regen = json!({"id":save.id,"revision":3,"action":"regenerate"});
    let new = app.run(&regen, "", "", &|_| {}).unwrap();
    assert!(new["player"]["铜钥匙"].is_null());
    let simulated = app
        .run(
            &json!({"id":save.id,"revision":4,"action":"simulate"}),
            "",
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
    assert!(app.run(&a, "", "", &|_| app.stop()).is_err());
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
fn reply_stream_hides_split_mvu_tags_and_preserves_prose() {
    for (raw, expected) in [
        (
            "甲<UpdateVariable>[]</UpdateVariable>乙<UpdateVariable><JSONPatch>[]</JSONPatch></UpdateVariable>丙",
            "甲乙丙",
        ),
        ("甲<UpdateVariable>坏补丁</UpdateVariable>乙", "甲乙"),
        ("甲<UpdateVariable>没有结束</UpdateVari", "甲"),
        ("甲<UpdateVarX乙<UpdateVari", "甲<UpdateVarX乙<UpdateVari"),
        ("甲<<UpdateVariable>[]</UpdateVariable>乙", "甲<乙"),
    ] {
        let mut visible = VisibleReply::default();
        let mut live = String::new();
        for ch in raw.chars() {
            visible.push(ch.encode_utf8(&mut [0; 4]), |part| live.push_str(part));
            assert!(expected.starts_with(&live));
        }
        visible.finish(|part| live.push_str(part));
        assert_eq!(live, expected);
        assert_eq!(Turn::new("assistant", raw.into()).spoken(), expected);
        assert_eq!(Turn::new("user", raw.into()).spoken(), raw);
    }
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
    let sent = app.run(&request("send", 1), "", "", &|_| {})?;
    let turn = &sent["save"]["turns"][2]["id"];
    drop(app);
    let app = Tavern::new(name);
    assert_eq!(
        app.transaction(|c| db::load(c, &save.id))?.pending(),
        Some(2)
    );
    let mut bad = request("simulate", 2);
    bad["connection"] = json!("missing");
    assert!(app.run(&bad, "", "", &|_| {}).is_err());
    let before = app.run(&request("simulate", 2), "", "", &|_| {})?;
    assert!(!before["player"]["铜钥匙"].is_null());
    let mut edit = request("edit", 3);
    edit["turn"] = turn.clone();
    edit["text"] = json!("她把钥匙锁进抽屉。");
    let edited = app.transaction(|c| dispatch(c, &edit))?;
    assert!(edited["player"]["铜钥匙"].is_null());
    let after = app.run(&request("simulate", 4), "", "", &|_| {})?;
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
    for key in ["events", "ec_log"] {
        let mut orphan = original.clone();
        orphan[key]["orphan"] = json!([]);
        assert!(
            app.transaction(|c| db::restore(c, &orphan)).is_err(),
            "{key}"
        );
    }
    let mut truncated = original.clone();
    truncated["saves"] = json!([]);
    assert!(app.transaction(|c| db::restore(c, &truncated)).is_err());
    assert_eq!(app.transaction(|c| db::list(c, true))?, original);
    Ok(())
}

#[test]
fn backup_preview_uses_real_restore_without_touching_the_open_database() -> Result<()> {
    let (source, mut save) = fixture();
    let (live, other) = fixture();
    let before = live.transaction(|c| db::list(c, true))?;
    source.transaction(|c| {
        save.write_variables("user", &json!({"action":"ec_correct","path":"/序号","value":u64::MAX}))?;
        db::persist(c,&mut save,"ec_correct")?;
        let mut branch = save.fork(0);
        db::persist(c,&mut branch,"branch")?;
        dispatch(c,&json!({"action":"import","kind":"card","bytes":STANDARD.encode(include_bytes!("../tests/v2.png"))}))?;
        Ok(())
    })?;
    let call = |app: &Tavern, input: V| -> V {
        serde_json::from_str(&app.call(input.to_string())).unwrap()
    };
    let export = json!({"action":"backup","as_json":true});
    let raw = call(&source, export.clone())["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(raw.contains("18446744073709551615"));
    let preview = json!({"action":"inspect_backup","backup":format!("\u{feff}{raw}")});
    let summary = call(&live, preview.clone());
    assert_eq!(
        summary,
        json!({"ok":{"library":2,"originals":1,"saves":2,"messages":2,"events":3,"legacy":false}})
    );
    let mut broken: V = serde_json::from_str(&raw)?;
    broken["events"][&save.id][1]["revision"] = json!(42);
    for invalid in [json!("{"), json!(raw.clone() + " trailing"), broken] {
        for action in ["inspect_backup", "restore"] {
            assert!(call(&live, json!({"action":action,"backup":invalid}))["error"].is_string());
        }
    }
    assert_eq!(live.transaction(|c| db::list(c, true))?, before);
    assert!(live.transaction(|c| db::load(c, &other.id)).is_ok());
    let mut confirm = preview;
    confirm["action"] = json!("restore");
    assert!(call(&live, confirm)["ok"].is_object());
    assert_eq!(call(&live, export)["ok"], raw);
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

#[test]
fn migration_backs_up_real_wal_db_and_keeps_failed_source() -> Result<()> {
    for (version, broken) in [
        (1, false),
        (2, false),
        (2, true),
        (3, false),
        (3, true),
        (4, false),
        (4, true),
    ] {
        let dir = std::env::temp_dir().join(uid());
        std::fs::create_dir(&dir)?;
        let path = dir.join("story.db");
        let (engine, mut save) = fixture();
        save.actor.clear();
        save.turns[0].choices[0] = r#"守夜正文<UpdateVariable>[{"op":"add","path":"/线索","value":"变量载荷"}]</UpdateVariable>"#.into();
        save.turns[0].script = json!([{"op":"replace","path":"/灯火","value":0}]);
        let archive = engine.transaction(|c| db::list(c, true))?;
        let c = Connection::open(&path)?;
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA wal_autocheckpoint=0;",
        )?;
        c.execute_batch(include_str!("../migrations/001.sql"))?;
        let card = &archive["library"][0];
        c.execute(
            "INSERT INTO library VALUES(?,'card',?)",
            rusqlite::params![save.card, card["body"].to_string()],
        )?;
        let raw = json!(save).to_string();
        c.execute(
            "INSERT INTO saves VALUES(?,1,?,1)",
            rusqlite::params![save.id, raw],
        )?;
        c.execute(
            "INSERT INTO snapshots VALUES(?,1,?)",
            rusqlite::params![save.id, if broken { "{}" } else { &raw }],
        )?;
        let event = json_patch::diff(&V::Null, &json!(save));
        c.execute(
            "INSERT INTO events(save_id,revision,action,payload) VALUES(?,1,'create',?)",
            rusqlite::params![save.id, serde_json::to_string(&event)?],
        )?;
        if version >= 2 {
            c.execute_batch(include_str!("../migrations/002.sql"))?;
        }
        if version >= 3 {
            c.execute_batch(include_str!("../migrations/003.sql"))?;
            ec::write(&c, &save)?;
            c.execute(
                "INSERT INTO originals VALUES(?,'json',?,'[]')",
                rusqlite::params![save.card, include_bytes!("../samples/card.json").as_slice()],
            )?;
        }
        if version >= 4 {
            c.execute_batch(include_str!("../migrations/004.sql"))?;
        }
        // Keep this connection open so the upgrade really sees committed WAL rows.
        assert!(path.with_extension("db-wal").metadata()?.len() > 0);
        let opened = db::open(path.to_str().unwrap());
        drop(c);
        let backup = std::fs::read_dir(&dir)?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "sqlite"))
            .unwrap();
        let v = |c: &Connection| c.query_row("PRAGMA user_version", [], |r| r.get::<_, usize>(0));
        let old = Connection::open(backup)?;
        assert_eq!(v(&old)?, version);
        assert_eq!(
            old.query_row("SELECT body FROM saves", [], |r| r.get::<_, String>(0))?,
            raw
        );
        if version >= 2 {
            assert_eq!(
                db::search(&old, "变量载荷")?[&save.id]["turn"],
                save.turns[0].id
            );
        }
        drop(old);
        if broken {
            assert!(opened.is_err());
            let old = Connection::open(&path)?;
            assert_eq!(v(&old)?, version);
            assert_eq!(
                old.query_row("SELECT body FROM saves", [], |r| r.get::<_, String>(0))?,
                raw
            );
        } else {
            let upgraded = opened?;
            assert_eq!(v(&upgraded)?, 5);
            assert_eq!(json!(db::load(&upgraded, &save.id)?), json!(save));
            assert_eq!(
                db::search(&upgraded, "守夜正文")?[&save.id]["turn"],
                save.turns[0].id
            );
            assert_eq!(db::search(&upgraded, "变量载荷")?, object());
            ledger::verify(&upgraded, &save)?;
            if version >= 3 {
                assert_eq!(
                    upgraded.query_row("SELECT bytes FROM originals", [], |r| r
                        .get::<_, Vec<u8>>(0))?,
                    include_bytes!("../samples/card.json")
                );
            }
            assert!(arr(&ec::components(&upgraded, &save.id)?)
                .iter()
                .any(|x| x["name"] == "灯火" && x["owner"] == "script" && x["value"] == 0));
            let select = |index, revision| {
                dispatch(
                    &upgraded,
                    &json!({"id":save.id,"revision":revision,"action":"select","turn":save.turns[0].id,"index":index}),
                )
            };
            assert_eq!(select(1, 1)?["world"]["variables"]["灯火"], 1);
            assert_eq!(select(0, 2)?["world"]["variables"]["灯火"], 0);
            ledger::verify(&upgraded, &db::load(&upgraded, &save.id)?)?;
        }
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

#[test]
fn import_original_and_edited_files_survive_restore() -> Result<()> {
    use std::io::{Cursor, Write};
    let mut writer = zip::ZipWriter::new(Cursor::new(vec![]));
    writer.start_file("card.json", zip::write::SimpleFileOptions::default())?;
    writer.write_all(include_bytes!("../samples/card.json"))?;
    writer.start_file(
        "assets/avatar.png",
        zip::write::SimpleFileOptions::default(),
    )?;
    writer.write_all(include_bytes!("../tests/card.png"))?;
    let charx = writer.finish()?.into_inner();
    for raw in [
        charx,
        include_bytes!("../tests/card.png").to_vec(),
        include_bytes!("../tests/v2.png").to_vec(),
        b"\xef\xbb\xbf{ \"name\":\"V1\",\"unknown\":5 }\n".to_vec(),
    ] {
        let c = db::open(":memory:")?;
        let mut a = json!({"kind":"card","bytes":STANDARD.encode(&raw),"action":"inspect"});
        let preview = dispatch(&c, &a)?;
        assert!(arr(&db::list(&c, false)?["library"]).is_empty());
        a["action"] = json!("import");
        let id = nonempty(&dispatch(&c, &a)?, "id")?;
        let mut body = db::get(&c, &id, "card")?;
        let d = if body["data"].is_object() {
            &mut body["data"]
        } else {
            &mut body
        };
        d["name"] = json!("新名字");
        db::put(&c, &json!({"kind":"card","body":body,"id":id}))?;
        let backup = db::list(&c, true)?;
        let fresh = db::open(":memory:")?;
        db::restore(&fresh, &backup)?;
        assert_eq!(db::list(&fresh, true)?, backup);
        let original = dispatch(&fresh, &json!({"action":"export","id":id,"original":true}))?;
        assert_eq!(original["bytes"], a["bytes"]);
        assert_eq!(original["format"], preview["format"]);
        let exported = dispatch(&fresh, &json!({"action":"export","id":id}))?;
        let copy = dispatch(
            &fresh,
            &json!({"action":"import","kind":"card","bytes":exported["bytes"]}),
        )?;
        let edited = db::get(&fresh, s(&copy, "id"), "card")?;
        assert_eq!(import::data(&edited)["name"], "新名字");
        assert_eq!(
            import::data(&edited)["extensions"],
            import::data(&body)["extensions"]
        );
        assert_eq!(edited["unknown"], body["unknown"]);
    }
    Ok(())
}
#[test]
fn js_depth_placements_macros_commands_and_jsonl() -> Result<()> {
    let p = json!({"regex":[{"placement":[2],"markdownOnly":true,"minDepth":1,"maxDepth":2,"findRegex":"/(?<=x)(?<a>a+)b/g","replaceString":"$<a>!"}]});
    assert_eq!(js::apply(&p, "display", "assistant", 1, "xaab")?, "xaa!");
    for (stage, role, n) in [
        ("display", "assistant", 0),
        ("display", "assistant", 3),
        ("context", "assistant", 2),
        ("display", "user", 1),
    ] {
        assert_eq!(js::apply(&p, stage, role, n, "xaab")?, "xaab")
    }
    let (app, mut save) = fixture();
    let draft = compat::command(
        &mut save,
        "/setvar key=gold 3 | /incvar gold | /input {{pipe}} 金币",
    )?;
    assert_eq!(draft, "4 金币");
    assert_eq!(save.world()?.variables["gold"], 4);
    assert_eq!(
        compat::macros("{{getvar::gold}}", &save.world()?.variables, "a")?,
        "4"
    );
    let raw="{\"character_name\":\"林潮\"}\n{\"mes\":\"乙\",\"swipes\":[\"甲\",\"乙\"],\"swipe_id\":1}\n";
    app.transaction(|c| {
        let r = dispatch(
            c,
            &json!({"action":"import","kind":"chat","card":save.card,"bytes":STANDARD.encode(raw)}),
        )?;
        let migrated = db::load(c, s(&r, "session"))?;
        assert_eq!(migrated.turns[0].text(), "乙");
        assert_eq!(migrated.turns[0].choices.len(), 2);
        assert_eq!(migrated.pending(), None);
        Ok(())
    })
}
#[test]
fn lore_logic_and_token_budget() -> Result<()> {
    let (_, mut save) = fixture();
    save.turns.push(Turn::new("user", "a b".into()));
    for (logic, hits) in [(0, true), (1, true), (2, false), (3, false)] {
        let book = json!({"entries":[{"keys":["a"],"secondary_keys":["b","c"],"selective":true,"selectiveLogic":logic,"content":"hello world","scan_depth":1}]});
        assert_eq!(
            lore::select(&save, [&book, &V::Null], 2).len(),
            usize::from(hits)
        );
        assert!(lore::select(&save, [&book, &V::Null], 1).is_empty());
    }
    Ok(())
}

#[test]
fn legacy_archive_and_component_provenance() -> Result<()> {
    let (app, mut save) = fixture();
    // New stories now opt into embedded rules. Build the legacy fixture
    // explicitly so this still exercises an archive with no compat field.
    save.compat = object();
    app.transaction(|c| db::persist(c, &mut save, "legacy_fixture"))?;
    let mut old = app.transaction(|c| db::list(c, true))?;
    old.as_object_mut().unwrap().remove("originals");
    assert!(old["saves"][0].get("compat").is_none());
    let fresh = Tavern::new(":memory:".into());
    fresh.transaction(|c|{
        db::restore(c,&old)?;
        let mut restored = db::load(c,&save.id)?;
        assert_eq!(json!(restored),json!(save));
        compat::command(&mut restored,"/setvar key=entities {\"ship\":{\"type\":\"boat\",\"components\":{\"location\":\"port\"}}}")?;
        db::persist(c,&mut restored,"command")?;
        let rows=ec::components(c,&save.id)?;
        let part=arr(&rows).iter().find(|x| x["entity"]=="entity:ship").unwrap();
        assert_eq!(part["source"],save.turns[0].id);
        assert_eq!(part["value"],"port");
        assert_eq!(part["revision"],restored.revision);
        assert!(checked(c,&json!({"id":save.id,"revision":save.revision})).is_err());
        Ok(())
    })
}

#[test]
fn unsupported_quick_reply_and_invalid_display_are_recoverable() -> Result<()> {
    let (app, mut save) = fixture();
    app.transaction(|c|{
        let report=dispatch(c,&json!({"action":"inspect","kind":"quick","bytes":STANDARD.encode(r#"{"qrList":[{"message":"/echo a | /unknown b"}]}"#)}))?;
        assert!(report.to_string().contains("/unknown"));
        assert!(compat::command(&mut save,"/setvar key=x 3 | /unknown b").is_err());
        assert!(save.world()?.variables.get("x").is_none());
        let mut card=db::get(c,&save.card,"card")?;
        card["data"]["extensions"]["regex_scripts"]=json!([{"findRegex":"/[/g","markdownOnly":true}]);
        db::put(c,&json!({"kind":"card","id":save.card,"body":card}))?;
        save.compat=json!({"embedded":true});
        let opened=view(c,&save)?;
        assert_eq!(opened["display"][0],save.turns[0].spoken());
        assert!(!s(&opened,"display_error").is_empty());
        Ok(())
    })
}

#[test]
fn lore_js_keys_and_example_positions() -> Result<()> {
    let (app, save) = fixture();
    app.transaction(|c| {
        let mut card = db::get(c, &save.card, "card")?;
        card["data"]["mes_example"] = json!("EXAMPLES");
        card["data"]["character_book"] = json!({"entries":[
            {"constant":true,"position":5,"content":"PRE"},
            {"constant":true,"position":6,"content":"POST"},
            {"constant":true,"position":4,"depth":0,"content":"LAST"}]});
        db::put(c, &json!({"kind":"card","id":save.card,"body":card}))?;
        let preview = prompt::preview(c, &save)?;
        let rows: Vec<_> = arr(&preview["request"]["messages"])
            .iter()
            .map(|r| s(r, "content"))
            .collect();
        assert!(rows.windows(3).any(|w| w == ["PRE", "EXAMPLES", "POST"]));
        assert_eq!(rows.last(), Some(&"LAST"));
        let mut other = save.clone();
        other.turns.push(Turn::new("user", "abcd".into()));
        let book = json!({"entries":[{"key":["/(?<=ab)cd/"],"content":"hit"}]});
        assert_eq!(lore::select(&other, [&book, &V::Null], 10).len(), 1);
        Ok(())
    })
}

#[test]
fn unsupported_lore_template_is_reported_without_blocking_other_entries() -> Result<()> {
    let (app, save) = fixture();
    let book = json!({"entries":[{"constant":true,"content":"<% const complex = function () {} %>raw"},{"constant":true,"content":"visible"}]});
    app.transaction(|c| {
        let report = dispatch(
            c,
            &json!({"action":"inspect","kind":"book","bytes":STANDARD.encode(book.to_string())}),
        )?;
        assert!(report.to_string().contains("预检"));
        let (hits, rejected) = lore::evaluate(&save, [&book, &V::Null], 100, &object(), &object())?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["content"], "visible");
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0]["id"], "0:0");
        Ok(())
    })
}

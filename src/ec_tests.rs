//! End-to-end checks through the same dispatch and generation paths as the client.
use super::*;

const COMPONENT: &str = "/entities/lin/components/profile";
const NAME: &str = "/entities/lin/components/profile/name";
const PLACE: &str = "/entities/lin/components/profile/place";
const ITEMS: &str = "/entities/lin/components/profile/items";
const SECRET: &str = "/entities/lin/components/profile/secret";

fn story(patch: V) -> Result<(Arc<Tavern>, V)> {
    let app = Tavern::new(":memory:".into());
    let initial = app.transaction(|c| {
        let ext = json!({
            "schemas":{"profile":{"version":2,"fields":{
                "name":{"type":"string","locked":true},
                "place":{"type":"string"},
                "items":{"type":"array","policy":"append"},
                "secret":{"type":"string","visibility":["船长"]},
                "letters":{"type":"array","visibility":[]},
                "notes":{"type":"object","visibility":[]}
            }}},
            "variables":{"entities":{"lin":{"type":"npc","components":{"profile":{
                "name":"林潮","place":"码头","items":["海图"],"secret":"雾岛灯号",
                "letters":["密信"],"notes":{}
            }}}}}
        });
        let card = db::put(
            c,
            &json!({"kind":"card","body":{"name":"林潮","first_mes":"船靠岸了。",
            "extensions":{"native_tavern":ext}}}),
        )?;
        // Only the first mock reply hands over the key. Regeneration keeps it.
        let rule = json!({"stage":"output","findRegex":"/^.*钥匙交到你手里.*$/",
            "replaceString":format!("$&<UpdateVariable>{patch}</UpdateVariable>")});
        let preset = db::put(c, &json!({"kind":"preset","body":{"regex":[rule]}}))?;
        dispatch(
            c,
            &json!({"action":"create","card":card["id"],"preset":preset["id"]}),
        )
    })?;
    Ok((app, initial))
}

fn request(app: &Tavern, session: &V, mut a: V) -> Result<V> {
    a["id"] = session["save"]["id"].clone();
    a["revision"] = session["save"]["revision"].clone();
    match s(&a, "action") {
        "send" | "regenerate" | "simulate" => app.run(&a, "", "", &|_| {}),
        _ => app.transaction(|c| dispatch(c, &a)),
    }
}

fn profile(session: &V) -> &V {
    session["world"]["variables"].pointer(COMPONENT).unwrap()
}

#[test]
fn denied_ai_patch_keeps_dialogue_and_audit_after_restore() -> Result<()> {
    let (app, start) = story(json!([
        {"op":"replace","path":PLACE,"value":"甲板"},
        {"op":"replace","path":NAME,"value":"冒名者","source":"user"}
    ]))?;
    let sent = request(&app, &start, json!({"action":"send","text":"钥匙"}))?;
    assert!(sent["display"][2]
        .as_str()
        .unwrap()
        .contains("钥匙交到你手里"));
    assert!(!sent["display"].to_string().contains("冒名者"));
    assert_eq!(profile(&sent), profile(&start));
    let done = request(&app, &sent, json!({"action":"simulate"}))?;
    assert_eq!(profile(&done), profile(&start));
    let history = request(&app, &done, json!({"action":"ec_history"}))?;
    let rejected = arr(&history)
        .iter()
        .find(|e| e["source"] == "ai" && e["path"] == NAME && !s(e, "reason").is_empty())
        .expect("locked AI write must be audited");
    assert_eq!(rejected["branch_id"], start["save"]["id"]);
    assert_eq!(rejected["message_id"], sent["save"]["turns"][2]["id"]);
    assert_eq!(rejected["schema_version"], 2);
    assert!(!s(rejected, "variant_id").is_empty());
    assert!(!s(rejected, "transaction_id").is_empty());
    assert!(rejected["time"].as_u64().unwrap() > 0);
    let backup = app.transaction(|c| db::list(c, true))?;
    let fresh = Tavern::new(":memory:".into());
    fresh.transaction(|c| db::restore(c, &backup))?;
    assert_eq!(
        request(&fresh, &done, json!({"action":"ec_history"}))?,
        history
    );
    assert_eq!(
        profile(&request(&fresh, &done, json!({"action":"open"}))?),
        profile(&start)
    );
    Ok(())
}

#[test]
fn generated_changes_follow_selected_reply_and_branch() -> Result<()> {
    let (app, start) = story(json!([
        {"op":"replace","path":PLACE,"value":"甲板"},
        {"op":"add","path":format!("{ITEMS}/-"),"value":"铜钥匙"}
    ]))?;
    let sent = request(&app, &start, json!({"action":"send","text":"钥匙"}))?;
    let id = &sent["save"]["turns"][2]["id"];
    let done = request(&app, &sent, json!({"action":"simulate"}))?;
    assert_eq!(profile(&done)["place"], "甲板");
    assert_eq!(profile(&done)["items"], json!(["海图", "铜钥匙"]));
    let fork = request(&app, &done, json!({"action":"branch","turn":id}))?;
    assert_ne!(fork["save"]["id"], done["save"]["id"]);
    assert_eq!(profile(&fork), profile(&done));
    let other = request(&app, &done, json!({"action":"regenerate"}))?;
    assert_eq!(profile(&other), profile(&start));
    let back = request(&app, &other, json!({"action":"select","turn":id,"index":0}))?;
    assert_eq!(profile(&back), profile(&done));
    let removed = request(&app, &back, json!({"action":"delete","turn":id}))?;
    assert_eq!(removed["world"]["variables"], start["world"]["variables"]);
    assert_eq!(
        profile(&request(&app, &fork, json!({"action":"open"}))?),
        profile(&done)
    );
    let restored = request(
        &app,
        &removed,
        json!({"action":"rollback","target":done["save"]["revision"]}),
    )?;
    assert_eq!(profile(&restored), profile(&done));
    let hidden = request(&app, &restored, json!({"action":"hide","turn":id}))?;
    assert_eq!(profile(&hidden), profile(&start));
    let edited = request(
        &app,
        &fork,
        json!({"action":"edit","turn":id,"text":"她收好钥匙。"}),
    )?;
    assert_eq!(profile(&edited), profile(&start));
    Ok(())
}

#[test]
fn selecting_the_current_greeting_preserves_later_batches_and_revision() -> Result<()> {
    let (app, start) = story(json!([{"op":"replace","path":PLACE,"value":"甲板"}]))?;
    let sent = request(&app, &start, json!({"action":"send","text":"钥匙"}))?;
    let done = request(&app, &sent, json!({"action":"simulate"}))?;
    let added = request(
        &app,
        &done,
        json!({"action":"script","patch":[
            {"op":"add","path":format!("{ITEMS}/-"),"value":"船票"}
        ]}),
    )?;
    let corrected = request(
        &app,
        &added,
        json!({"action":"ec_correct","path":PLACE,"value":"舱门","lock":true}),
    )?;
    let history = request(&app, &corrected, json!({"action":"ec_history"}))?;
    let same = request(
        &app,
        &corrected,
        json!({"action":"select","turn":start["save"]["turns"][0]["id"],"index":0}),
    )?;
    assert_eq!(same, corrected);
    assert_eq!(same["ec_locks"], json!([PLACE]));
    assert_eq!(profile(&same)["items"], json!(["海图", "船票"]));
    assert_eq!(
        request(&app, &same, json!({"action":"ec_history"}))?,
        history
    );
    Ok(())
}

#[test]
fn plugin_batches_are_atomic_and_cannot_claim_user_privileges() -> Result<()> {
    let (app, start) = story(json!([]))?;
    assert!(!start["panel_variables"].to_string().contains("雾岛灯号"));
    assert_eq!(
        start["panel_variables"].pointer(PLACE),
        Some(&json!("码头"))
    );
    let mut forged = profile(&start).clone();
    forged["name"] = json!("冒名者");
    for denied in [
        json!({"op":"replace","path":NAME,"value":"冒名者","source":"user"}),
        json!({"op":"replace","path":COMPONENT,"value":forged}),
        json!({"op":"remove","path":"/entities/lin"}),
        json!({"op":"move","from":NAME,"path":"/renamed"}),
        json!({"op":"copy","from":SECRET,"path":"/disclosed"}),
        json!({"op":"add","path":format!("{COMPONENT}/letters/-"),"value":"新信"}),
        json!({"op":"copy","from":PLACE,"path":format!("{COMPONENT}/letters/-")}),
        json!({"op":"copy","from":format!("{COMPONENT}/letters/0"),"path":format!("{ITEMS}/-")}),
        json!({"op":"add","path":format!("{COMPONENT}/notes/new"),"value":"记号"}),
        json!({"op":"replace","path":format!("{ITEMS}/0"),"value":"水壶"}),
        json!({"op":"remove","path":format!("{ITEMS}/0")}),
    ] {
        let attempt = json!({"action":"script","source":"user","patch":[
            {"op":"replace","path":PLACE,"value":"甲板"},denied
        ]});
        assert!(request(&app, &start, attempt).is_err(), "{denied}");
        let current = request(&app, &start, json!({"action":"open"}))?;
        assert_eq!(current["save"]["revision"], start["save"]["revision"]);
        assert_eq!(current["world"]["variables"], start["world"]["variables"]);
    }
    let history = request(&app, &start, json!({"action":"ec_history"}))?;
    assert!(arr(&history)
        .iter()
        .any(|e| e["source"] == "plugin" && e["path"] == NAME && !s(e, "reason").is_empty()));
    let append = json!({"action":"script","patch":[{"op":"add","path":format!("{ITEMS}/-"),"value":"水壶"}]});
    let accepted = request(&app, &start, append.clone())?;
    assert_eq!(profile(&accepted)["items"], json!(["海图", "水壶"]));
    assert!(request(&app, &start, append).is_err());
    assert_eq!(
        profile(&request(&app, &accepted, json!({"action":"open"}))?),
        profile(&accepted)
    );
    Ok(())
}

#[test]
fn correcting_a_fact_and_undoing_a_temporary_lock_preserves_history() -> Result<()> {
    let (app, start) = story(json!([]))?;
    let corrected = request(
        &app,
        &start,
        json!({"action":"ec_correct","path":NAME,"value":"林汐","lock":false}),
    )?;
    assert_eq!(profile(&corrected)["name"], "林汐");
    let locked = request(
        &app,
        &corrected,
        json!({"action":"ec_correct","path":PLACE,"value":"船舱","lock":true}),
    )?;
    assert_eq!(locked["ec_can_undo"], true);
    let move_ship =
        json!({"action":"script","patch":[{"op":"replace","path":PLACE,"value":"甲板"}]});
    assert!(request(&app, &locked, move_ship.clone()).is_err());
    let undone = request(&app, &locked, json!({"action":"ec_undo"}))?;
    assert_eq!(profile(&undone), profile(&corrected));
    let moved = request(&app, &undone, move_ship)?;
    assert_eq!(profile(&moved)["place"], "甲板");
    assert_eq!(profile(&moved)["name"], "林汐");
    let history = request(&app, &moved, json!({"action":"ec_history"}))?;
    assert!(arr(&history)
        .iter()
        .any(|e| e["source"] == "user" && e["value"] == "船舱" && e["path"] == PLACE));
    assert!(arr(&history)
        .windows(2)
        .all(|pair| pair[0]["sequence"].as_i64().unwrap() > pair[1]["sequence"].as_i64().unwrap()));
    Ok(())
}

#[test]
fn clocktower_sample_filters_views_and_restores_both_candidates() -> Result<()> {
    let app = Tavern::new(":memory:".into());
    let start = app.transaction(|c| {
        let card: V = serde_json::from_str(include_str!("../samples/ec-card.json"))?;
        let id = db::put(c, &json!({"kind":"card","body":card}))?;
        dispatch(c, &json!({"action":"create","card":id["id"]}))
    })?;
    let lead = &start["world"]["variables"]["entities"]["闻笙"]["components"];
    assert_eq!(lead["行踪"]["线索"], json!(["交班簿", "断齿轮"]));
    let panel = start["panel_variables"].to_string();
    assert!(
        panel.contains("核对失窃的报时单")
            && !panel.contains("三短一长")
            && !panel.contains("第七根")
    );
    let preview = request(&app, &start, json!({"action":"preview"}))?["request"].to_string();
    assert!(preview.contains("三短一长") && preview.contains("断齿轮"));
    assert!(!preview.contains("核对失窃的报时单") && !preview.contains("第七根"));
    let read = request(
        &app,
        &start,
        json!({"action":"command","text":"/getvar entities"}),
    )?;
    assert!(!s(&read, "draft").contains("三短一长"));
    let id = &start["save"]["turns"][0]["id"];
    let other = request(&app, &read, json!({"action":"select","turn":id,"index":1}))?;
    assert!(s(&other, "ec_warning").contains("锁定"));
    assert_eq!(other["world"]["variables"], start["save"]["variables"]);
    let back = request(&app, &other, json!({"action":"select","turn":id,"index":0}))?;
    assert_eq!(back["world"]["variables"], start["world"]["variables"]);
    let done = request(&app, &back, json!({"action":"skip"}))?;
    let trust = "/entities/闻笙与阿砚/components/关系/信任";
    assert!(request(
        &app,
        &done,
        json!({"action":"script","patch":[
        {"op":"replace","path":trust,"value":47},{"op":"replace","path":trust,"value":51}]})
    )
    .is_err());
    let corrected = request(
        &app,
        &done,
        json!({"action":"ec_correct","path":trust,"value":46,"lock":true}),
    )?;
    let other = request(
        &app,
        &corrected,
        json!({"action":"select","turn":id,"index":1}),
    )?;
    assert_eq!(other["ec_locks"], json!([]));
    let back = request(&app, &other, json!({"action":"select","turn":id,"index":0}))?;
    assert_eq!(back["ec_locks"], json!([trust]));
    assert_eq!(back["world"]["variables"].pointer(trust), Some(&json!(46)));
    let log = request(&app, &back, json!({"action":"ec_history"}))?;
    assert_eq!(
        arr(&log)
            .iter()
            .filter(|v| v["source"] == "ai" && !s(v, "reason").is_empty())
            .count(),
        2
    );
    Ok(())
}

#[test]
fn idempotent_requests_and_immutable_history_survive_reopen() -> Result<()> {
    let (app, start) = story(json!([]))?;
    let patch = json!({"action":"script","request_id":"one","patch":[{"op":"add","path":format!("{ITEMS}/-"),"value":"船票"}]});
    let accepted = request(&app, &start, patch.clone())?;
    let again = request(&app, &start, patch.clone())?;
    assert_eq!(again, accepted);
    let mut different = patch.clone();
    different["patch"][0]["value"] = json!("第二张船票");
    assert!(request(&app, &accepted, different).is_err());
    let denied = json!({"action":"script","request_id":"two","patch":[{"op":"replace","path":NAME,"value":"假名"}]});
    for _ in 0..2 {
        assert!(request(&app, &accepted, denied.clone()).is_err());
    }
    let archive = app.transaction(|c| db::list(c, true))?;
    let path = std::env::temp_dir().join(format!("nt-ec-{}.db", uid()));
    let file = path.to_string_lossy().into_owned();
    let fresh = Tavern::new(file.clone());
    fresh.transaction(|c| db::restore(c, &archive))?;
    drop(fresh);
    let reopened = Tavern::new(file);
    assert_eq!(request(&reopened, &start, patch)?, accepted);
    let log = request(&reopened, &accepted, json!({"action":"ec_history"}))?;
    assert_eq!(
        arr(&log).iter().filter(|e| e["source"] == "plugin").count(),
        2
    );
    reopened.transaction(|c| {
        assert!(c.execute("UPDATE ec_log SET time=1", []).is_err());
        assert!(c.execute("DELETE FROM ec_log", []).is_err());
        Ok(())
    })?;
    let mut broken = archive.clone();
    let id = s(&start["save"], "id");
    broken["ec_log"][id][1]["entry"]["batch"]["patch"][0]["value"] = json!("伪造记录");
    assert!(reopened.transaction(|c| db::restore(c, &broken)).is_err());
    assert_eq!(reopened.transaction(|c| db::list(c, true))?, archive);
    drop(reopened);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn restore_checks_archived_writes_even_after_the_reply_was_deleted() -> Result<()> {
    let (app, start) = story(json!([]))?;
    let corrected = request(
        &app,
        &start,
        json!({"action":"ec_correct","path":NAME,"value":"林汐"}),
    )?;
    let deleted = request(
        &app,
        &corrected,
        json!({"action":"delete","turn":start["save"]["turns"][0]["id"]}),
    )?;
    assert_eq!(profile(&deleted), profile(&start));
    let backup = app.transaction(|c| db::list(c, true))?;
    let fresh = Tavern::new(":memory:".into());
    fresh.transaction(|c| db::restore(c, &backup))?;
    let mut invalid = backup.clone();
    let rows = invalid["ec_log"][s(&start["save"], "id")]
        .as_array_mut()
        .unwrap();
    let record = rows
        .iter_mut()
        .find(|row| row["entry"]["batch"]["source"] == "user")
        .unwrap();
    record["entry"]["batch"]["patch"][0]["value"] = json!("错误姓名");
    assert!(fresh.transaction(|c| db::restore(c, &invalid)).is_err());
    assert_eq!(fresh.transaction(|c| db::list(c, true))?, backup);
    let restored = request(
        &fresh,
        &deleted,
        json!({"action":"rollback","target":corrected["save"]["revision"]}),
    )?;
    assert_eq!(profile(&restored), profile(&corrected));
    let again = fresh.transaction(|c| db::list(c, true))?;
    fresh.transaction(|c| db::restore(c, &again))?;
    Ok(())
}

#[test]
fn restore_checks_each_variable_revision_before_later_writes_overwrite_it() -> Result<()> {
    let (app, start) = story(json!([]))?;
    let first = request(
        &app,
        &start,
        json!({"action":"ec_correct","path":PLACE,"value":"甲板"}),
    )?;
    let second = request(
        &app,
        &first,
        json!({"action":"ec_correct","path":PLACE,"value":"舱门"}),
    )?;
    let archive = app.transaction(|c| db::list(c, true))?;
    let id = s(&start["save"], "id");
    let mut invalid = archive.clone();
    let records = invalid["ec_log"][id].as_array_mut().unwrap();
    let index = records
        .iter()
        .position(|row| row["entry"]["delta"].is_array())
        .unwrap();
    assert_eq!(records[index]["entry"]["delta"][0]["value"], "甲板");
    // The final value is still correct, but the journal now lies about revision 2.
    records[index]["entry"]["delta"][0]["value"] = json!("海底");
    assert!(db::inspect_backup(&invalid).is_err());
    for key in ["message_id", "variant_id", "action"] {
        let mut mismatch = archive.clone();
        mismatch["ec_log"][id][index]["entry"][key] = json!("不同记录");
        assert!(db::inspect_backup(&mismatch).is_err(), "{key}");
    }
    let fresh = Tavern::new(":memory:".into());
    fresh.transaction(|c| db::restore(c, &archive))?;
    let latest = request(&fresh, &second, json!({"action":"favorite"}))?;
    assert!(fresh.transaction(|c| db::restore(c, &invalid)).is_err());
    invalid["ec_log"][id].as_array_mut().unwrap().remove(index);
    for (i, row) in invalid["ec_log"][id]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        row["sequence"] = json!(i + 1);
    }
    assert!(fresh.transaction(|c| db::restore(c, &invalid)).is_err());
    assert_eq!(request(&fresh, &latest, json!({"action":"open"}))?, latest);
    Ok(())
}

#[test]
fn preview_recognizes_migration_baselines_later_than_revision_one() -> Result<()> {
    let (app, mut save) = super::tests::fixture();
    let mut old = app.transaction(|c| db::list(c, true))?;
    old.as_object_mut().unwrap().remove("ec_log");
    old.as_object_mut().unwrap().remove("originals");
    save.actor.clear();
    old["events"][&save.id][0]["patch"][0]["value"] = json!(save);
    let previous = json!(save);
    save.revision += 1;
    save.turns[0].script = json!([{"op":"replace","path":"/灯火","value":0}]);
    old["saves"][0] = json!(save);
    old["events"][&save.id].as_array_mut().unwrap().push(json!({
        "action":"script","revision":2,"patch":json_patch::diff(&previous,&json!(save))
    }));
    let preview = db::inspect_backup(&old)?;
    assert_eq!(preview["legacy"], true);
    assert_eq!(preview["events"], 2);
    app.transaction(|c| db::restore(c, &old))?;
    let opened = app.transaction(|c| view(c, &save))?;
    let corrected = request(
        &app,
        &opened,
        json!({"action":"ec_correct","path":"/灯火","value":2}),
    )?;
    request(&app, &corrected, json!({"action":"rollback","target":1}))?;
    let archive = app.transaction(|c| db::list(c, true))?;
    assert_eq!(archive["ec_log"][&save.id][0]["revision"], 2);
    assert_eq!(db::inspect_backup(&archive)?["legacy"], false);
    app.transaction(|c| db::restore(c, &archive))?;
    assert_eq!(app.transaction(|c| db::list(c, true))?, archive);
    Ok(())
}

#[test]
fn legacy_json_archive_without_variable_log_gets_a_baseline() -> Result<()> {
    let (app, mut save) = super::tests::fixture();
    save.actor.clear();
    let id = save.turns[0].id.clone();
    save.turns[0].script = json!([{"op":"replace","path":"/灯火","value":0}]);
    save.turns[0].patch = json!([{"op":"add","path":"/日志","value":"守夜"}]);
    let mut backup = app.transaction(|c| db::list(c, true))?;
    backup.as_object_mut().unwrap().remove("ec_log");
    backup["saves"][0] = json!(save);
    backup["events"][&save.id][0]["patch"][0]["value"] = json!(save);
    let origin = app.transaction(|c| {
        db::restore(c, &backup)?;
        ledger::verify(c, &save)?;
        assert_eq!(json!(db::load(c, &save.id)?), json!(save));
        view(c, &save)
    })?;
    assert_eq!(
        origin["world"]["variables"],
        json!({"灯火":0,"日志":"守夜"})
    );
    let other = request(
        &app,
        &origin,
        json!({"action":"select","turn":id,"index":1}),
    )?;
    assert_eq!(other["world"]["variables"], save.variables);
    let edited = request(
        &app,
        &other,
        json!({"action":"edit","turn":id,"text":"另一条开场"}),
    )?;
    let migrated = app.transaction(|c| db::list(c, true))?;
    let fresh = Tavern::new(":memory:".into());
    fresh.transaction(|c| db::restore(c, &migrated))?;
    let back = request(
        &fresh,
        &edited,
        json!({"action":"select","turn":id,"index":0}),
    )?;
    assert_eq!(back["world"]["variables"], origin["world"]["variables"]);
    let changed = request(
        &fresh,
        &back,
        json!({"action":"edit","turn":id,"text":"不再守夜"}),
    )?;
    assert_eq!(changed["world"]["variables"], save.variables);
    let rolled = request(&fresh, &changed, json!({"action":"rollback","target":1}))?;
    assert_eq!(rolled["world"]["variables"], origin["world"]["variables"]);
    fresh.transaction(|c| ledger::verify(c, &db::load(c, &save.id)?))
}

#[test]
fn malformed_payload_and_locked_simulation_keep_prose_and_history() -> Result<()> {
    let app = Tavern::new(":memory:".into());
    let start=app.transaction(|c|{
        let id=db::put(c,&json!({"kind":"card","body":{"name":"看守人","first_mes":"甲<UpdateVariable>bad</UpdateVariable>乙",
            "extensions":{"native_tavern":{"initial":{"facts":{"铜钥匙":{"text":"寄存在灯塔","known":["*"],"kind":"物品","locked":true}},"memories":[]}}}}}))?;
        dispatch(c,&json!({"action":"create","card":id["id"]}))
    })?;
    assert_eq!(start["display"][0], "甲乙");
    assert!(s(&start, "ec_warning").contains("解析"));
    let sent = request(&app, &start, json!({"action":"send","text":"钥匙"}))?;
    let done = request(&app, &sent, json!({"action":"simulate"}))?;
    assert_eq!(done["player"]["铜钥匙"][1]["text"], "寄存在灯塔");
    let log = request(&app, &done, json!({"action":"ec_history"}))?;
    assert!(arr(&log)
        .iter()
        .any(|e| e["path"] == "/facts/铜钥匙" && s(e, "reason").contains("锁定")));
    Ok(())
}

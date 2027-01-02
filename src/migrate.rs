use crate::*;
use rusqlite::DatabaseName;
const STEPS: [&str; 5] = [
    include_str!("../migrations/001.sql"),
    include_str!("../migrations/002.sql"),
    include_str!("../migrations/003.sql"),
    include_str!("../migrations/004.sql"),
    include_str!("../migrations/005.sql"),
];
fn verify(c: &Connection) -> Result<()> {
    if c.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? != "ok"
        || c.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err("数据库完整性检查失败".into());
    }
    Ok(())
}
fn upgrade(c: &Connection, version: usize) -> Result<()> {
    let tx = c.unchecked_transaction()?;
    for sql in &STEPS[version..] {
        tx.execute_batch(sql)?;
    }
    let mut stmt = tx.prepare("SELECT id,revision,body FROM saves")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let save: Save = serde_json::from_str(&r.get::<_, String>(2)?)?;
        save.validate()?;
        if save.id != r.get::<_, String>(0)? || save.revision != r.get::<_, i64>(1)? {
            return Err("迁移前存档版本不一致".into());
        }
        db::index(&tx, &save)?;
        ledger::write(&tx, None, &save, "migration")?;
        ledger::verify(&tx, &save)?;
        if json!(db::load(&tx, &save.id)?) != json!(save)
            || json!(db::replay(&tx, &save.id, save.revision)?) != json!(save)
        {
            return Err("迁移前后存档不一致".into());
        }
    }
    drop(rows);
    drop(stmt);
    verify(&tx)?;
    tx.commit()?;
    Ok(())
}
pub fn open(path: &str) -> Result<Connection> {
    let mut c = Connection::open(path)?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")?;
    let version: usize = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > STEPS.len() {
        return Err("需要更新应用才能读取数据库".into());
    }
    if version < STEPS.len() {
        if version==0 && c.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",[],|r|r.get::<_,usize>(0))?!=0{return Err("未知数据库，请先检查原文件".into())}
        if version == 0 || path == ":memory:" {
            upgrade(&c, version)?;
        } else {
            verify(&c)?;
            let backup = format!("{path}.before-v{version}-{}.sqlite", uid());
            let stage = format!("{backup}.stage");
            c.backup(DatabaseName::Main, &backup, None)?;
            let old = Connection::open(&backup)?;
            verify(&old)?;
            old.backup(DatabaseName::Main, &stage, None)?;
            drop(old);
            let result = (|| -> Result<()> {
                let staged = Connection::open(&stage)?;
                staged.execute_batch("PRAGMA foreign_keys=ON;PRAGMA synchronous=FULL;")?;
                upgrade(&staged, version)?;
                verify(&staged)?;
                drop(staged);
                // SQLite backup destination is one atomic write transaction, also for WAL databases.
                c.restore(
                    DatabaseName::Main,
                    &stage,
                    None::<fn(rusqlite::backup::Progress)>,
                )?;
                if let Err(e) = verify(&c) {
                    c.restore(
                        DatabaseName::Main,
                        &backup,
                        None::<fn(rusqlite::backup::Progress)>,
                    )?;
                    return Err(e);
                }
                Ok(())
            })();
            let _ = std::fs::remove_file(&stage);
            result.map_err(|e| format!("升级失败，已保留旧库及备份 {backup}。{e}"))?;
        }
    }
    c.execute_batch("PRAGMA journal_mode=WAL;")?;
    Ok(c)
}

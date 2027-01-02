-- A transaction is one ordered batch. Only deletion of the owning save (full restore)
-- can remove history. Changing a selection appends a new event.
CREATE TABLE ec_log (
    save_id TEXT NOT NULL,
    sequence INTEGER NOT NULL CHECK(sequence > 0),
    revision INTEGER NOT NULL,
    time INTEGER NOT NULL,
    entry TEXT NOT NULL CHECK(json_valid(entry)),
    PRIMARY KEY(save_id,sequence),
    FOREIGN KEY(save_id,revision) REFERENCES events(save_id,revision) ON DELETE CASCADE
);
CREATE TRIGGER ec_no_update BEFORE UPDATE ON ec_log BEGIN
    SELECT RAISE(ABORT, 'EC records are immutable');
END;
CREATE TRIGGER ec_no_delete BEFORE DELETE ON ec_log
WHEN EXISTS(SELECT 1 FROM saves WHERE id=old.save_id) BEGIN
    SELECT RAISE(ABORT, 'EC records are immutable');
END;
CREATE INDEX ec_request ON ec_log(save_id,json_extract(entry,'$.batch.request_id'));
PRAGMA user_version=4;

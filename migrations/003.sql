ALTER TABLE library RENAME TO old_library;
CREATE TABLE library (
 id TEXT PRIMARY KEY,
 kind TEXT NOT NULL CHECK(kind IN ('card','persona','connection','preset','book','settings','regex','macro','quick','script','chat')),
 body TEXT NOT NULL CHECK(json_valid(body))
);
INSERT INTO library SELECT * FROM old_library ORDER BY rowid;
DROP TABLE old_library;
CREATE TABLE originals (
 id TEXT PRIMARY KEY REFERENCES library(id) ON DELETE CASCADE,
 format TEXT NOT NULL, bytes BLOB NOT NULL, report TEXT NOT NULL CHECK(json_valid(report))
);
CREATE TABLE messages (
 save_id TEXT NOT NULL REFERENCES saves(id) ON DELETE CASCADE,
 ordinal INTEGER NOT NULL, turn_id TEXT NOT NULL,
 role TEXT NOT NULL, selected INTEGER NOT NULL, hidden INTEGER NOT NULL,
 metadata TEXT NOT NULL CHECK(json_valid(metadata)),
 PRIMARY KEY(save_id,turn_id), UNIQUE(save_id,ordinal)
);
CREATE TABLE variants (
 save_id TEXT NOT NULL, turn_id TEXT NOT NULL, variant INTEGER NOT NULL, content TEXT NOT NULL,
 PRIMARY KEY(save_id,turn_id,variant),
 FOREIGN KEY(save_id,turn_id) REFERENCES messages ON DELETE CASCADE
);
CREATE TABLE entities (
 save_id TEXT NOT NULL REFERENCES saves(id) ON DELETE CASCADE, entity_id TEXT NOT NULL,
 kind TEXT NOT NULL, PRIMARY KEY(save_id,entity_id)
);
CREATE TABLE components (
 save_id TEXT NOT NULL, entity_id TEXT NOT NULL, name TEXT NOT NULL, owner TEXT NOT NULL,
 source TEXT NOT NULL, revision INTEGER NOT NULL, payload TEXT NOT NULL CHECK(json_valid(payload)),
 PRIMARY KEY(save_id,entity_id,name),
 FOREIGN KEY(save_id,entity_id) REFERENCES entities ON DELETE CASCADE
);
CREATE INDEX by_source ON components(save_id,source);
PRAGMA user_version=3;

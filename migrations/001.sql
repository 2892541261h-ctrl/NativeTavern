CREATE TABLE IF NOT EXISTS library (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('card','persona','connection','preset','book','settings')),
    body TEXT NOT NULL CHECK(json_valid(body))
);
CREATE TABLE saves (
    id TEXT PRIMARY KEY,
    revision INTEGER NOT NULL CHECK(revision >= 0),
    body TEXT NOT NULL CHECK(json_valid(body)),
    updated INTEGER NOT NULL
);
CREATE TABLE events (
    seq INTEGER PRIMARY KEY,
    save_id TEXT NOT NULL REFERENCES saves(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    action TEXT NOT NULL,
    payload TEXT NOT NULL CHECK(json_valid(payload)),
    UNIQUE(save_id,revision)
);
CREATE TABLE snapshots (
    save_id TEXT NOT NULL REFERENCES saves(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    body TEXT NOT NULL CHECK(json_valid(body)),
    PRIMARY KEY(save_id,revision)
);
CREATE VIRTUAL TABLE recall USING fts5(save_id UNINDEXED, source UNINDEXED, content, tokenize='unicode61');
PRAGMA user_version=1;

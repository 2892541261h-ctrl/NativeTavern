-- Optional semantic retrieval cache. Contents are rebuilt on demand and are
-- intentionally omitted from NativeTavern/1 backups.
CREATE TABLE embeddings (
    save_id TEXT NOT NULL REFERENCES saves(id) ON DELETE CASCADE,
    source_id TEXT NOT NULL,
    model TEXT NOT NULL,
    content TEXT NOT NULL,
    dimensions INTEGER NOT NULL CHECK(dimensions > 0 AND dimensions <= 4096),
    vector BLOB NOT NULL,
    PRIMARY KEY(save_id, source_id, model),
    CHECK(length(vector) = dimensions * 4)
);
CREATE INDEX embeddings_by_model ON embeddings(save_id, model);
PRAGMA user_version=5;

-- Preserve complete words and Chinese substrings across the whole visible conversation.
CREATE VIRTUAL TABLE story_search USING fts5(
    save_id UNINDEXED,
    turn_id UNINDEXED,
    content,
    tokenize='trigram'
);
INSERT INTO story_search(save_id,turn_id,content)
SELECT s.id, json_extract(t.value,'$.id'),
       json_extract(t.value,'$.choices[' || json_extract(t.value,'$.selected') || ']')
FROM saves AS s, json_each(s.body,'$.turns') AS t
WHERE json_extract(t.value,'$.hidden')=0;
CREATE TRIGGER delete_story_index AFTER DELETE ON saves BEGIN
    DELETE FROM story_search WHERE save_id=old.id;
    DELETE FROM recall WHERE save_id=old.id;
END;
PRAGMA user_version=2;

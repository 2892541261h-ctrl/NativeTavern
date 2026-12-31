SELECT save_id,turn_id,content FROM story_search
WHERE story_search MATCH ?1
ORDER BY rowid DESC

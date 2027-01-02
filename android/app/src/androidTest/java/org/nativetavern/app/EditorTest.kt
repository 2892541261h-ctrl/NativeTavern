package org.nativetavern.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class EditorTest {
    @Test fun loadingBatchesPreserveLineBreaksUnicodeAndLongParagraphs() {
        val text = "文".repeat(8191) + "🌙\r\n" + "海".repeat(60_000) + "\n" +
            "a\nb\n".repeat(10_000) + "最后一行"
        val result = StringBuilder()
        while (result.length < text.length) {
            val end = documentBatchEnd(text,result.length)
            assertTrue(end in (result.length+1)..text.length)
            assertTrue(end == text.length || text[end-1] == '\n')
            result.append(text,result.length,end)
        }
        assertEquals(text,result.toString())
    }

    @Test fun largePngDraftKeepsImageOutOfEditableJsonAndPreservesNestedValues() {
        val avatar = "A".repeat(4 * 1024 * 1024)
        val greeting = "夜色🌙\n".repeat(12_000)
        val number = "18446744073709551615"
        val extension = obj("values" to JSONArray().put(number.toBigInteger()).put(JSONObject.NULL))
        val original = obj("_avatar_png" to avatar, "data" to obj("name" to "原名",
            "first_mes" to greeting, "extensions" to extension))
        val draft = original.editorFields().cloneJson().withEditorAvatar(original)
        draft.data().put("name", "新名")
        assertEquals("原名", original.data().str("name"))
        assertSame(avatar, draft.get("_avatar_png"))
        val raw = draft.editorFields().toString(2)
        assertFalse(raw.contains("_avatar_png"))
        val edited = readJsonObject(raw).withEditorAvatar(draft)
        assertSame(avatar, edited.get("_avatar_png"))
        assertEquals("新名", edited.data().str("name"))
        assertEquals(greeting, edited.data().str("first_mes"))
        val values = edited.data().child("extensions").getJSONArray("values")
        assertEquals(number, values.get(0).toString())
        assertTrue(values.isNull(1))
    }

    @Test fun textCardDraftDoesNotGainAnImage() {
        val original = obj("name" to "原名")
        val draft = original.editorFields().cloneJson().withEditorAvatar(original)
        draft.put("name", "新名")
        assertFalse(draft.has("_avatar_png"))
        assertEquals("原名", original.str("name"))
    }
}

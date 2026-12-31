package org.nativetavern.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PolicyTest {
    @Test fun networkIsOptIn() {
        val sites = setOf("https://example.org")
        val get = obj("action" to "get","url" to "https://example.org/path")
        assertFalse(allowedCommand(get,emptySet()))
        assertTrue(allowedCommand(get,sites))
        for (url in listOf("http://example.org","https://other.example.org","file:///tmp/data","https://example.org:8080")) {
            assertFalse(allowedCommand(get.put("url",url),sites))
        }
    }
    @Test fun noForeignSaveOrCredentials() {
        assertFalse(allowedCommand(obj("action" to "readKey"),emptySet()))
        assertFalse(allowedCommand(obj("action" to "patch","save" to "other","patch" to JSONArray()),emptySet()))
        val view = obj("save" to obj("turns" to JSONArray().put(obj("hidden" to true))),
            "display" to JSONArray().put("secret"),"key" to "secret",
            "world" to obj("facts" to obj("hidden" to "secret"),"variables" to obj("lamp" to 1)))
        val panel = panelState(view)
        assertFalse(panel.toString().contains("secret"))
        assertEquals(1,panel.getJSONObject("variables").getInt("lamp"))
    }
}

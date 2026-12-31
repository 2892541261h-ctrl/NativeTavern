package org.nativetavern.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.native_tavern.Listener
import uniffi.native_tavern.Tavern

@RunWith(AndroidJUnit4::class)
class NativeTest {
    @Test fun mockConversationAcrossUniFfi() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val core = Tavern(":memory:")
        val sample = context.assets.open("card.json").bufferedReader().use { JSONObject(it.readText()) }
        fun call(args: JSONObject) = decode(core.call(args.toString())) as JSONObject
        val card = call(obj("action" to "put","kind" to "card","body" to sample))
        val view = call(obj("action" to "create","card" to card.str("id")))
        val id = view.child("save").str("id")
        val output = StringBuilder()
        val listener = object : Listener {
            override fun token(piece: String) { output.append(piece) }
        }
        fun generate(mode: String, revision: Int): JSONObject {
            val request = obj("action" to mode,"id" to id,"revision" to revision,"text" to "钥匙")
            return decode(core.generate(request.toString(),"",listener)) as JSONObject
        }
        val sent = generate("send",1)
        assertEquals(2,sent.getInt("pending"))
        assertTrue(output.contains("钥匙"))
        val result = generate("simulate",2)
        assertTrue(result.isNull("pending"))
        assertTrue(result.child("player").has("铜钥匙"))
        assertFalse(result.child("player").has("幕后"))
        val backup = call(obj("action" to "backup"))
        call(obj("action" to "restore","backup" to backup))
        assertEquals(3,call(obj("action" to "open","id" to id)).child("save").getInt("revision"))
    }
}

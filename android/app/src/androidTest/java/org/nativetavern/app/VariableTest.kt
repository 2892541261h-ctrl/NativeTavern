package org.nativetavern.app

import android.util.Base64
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.native_tavern.Tavern

@RunWith(AndroidJUnit4::class)
class VariableTest {
    @Test fun bundledClocktowerCardReplaysOnlySelectedCandidate() {
        val core = Tavern(":memory:")
        fun call(request: JSONObject) = decode(core.call(request.toString()))
        val bytes = InstrumentationRegistry.getInstrumentation().targetContext.assets
            .open("ec-card.json").use { it.readBytes() }
        val input = obj("kind" to "card","bytes" to Base64.encodeToString(bytes,Base64.NO_WRAP))
        val inspection = call(input.put("action","inspect")) as JSONObject
        assertEquals("闻笙",inspection.str("name"))
        assertTrue(inspection.getJSONArray("report").toString().contains("EC 组件规则"))
        val card = call(input.put("action","import")) as JSONObject
        var view = call(obj("action" to "create","card" to card.str("id"))) as JSONObject
        val greeting = view.child("save").rows("turns").single().str("id")
        fun request(action: String) = obj("action" to action,"id" to view.child("save").str("id"),
            "revision" to view.child("save").getLong("revision"))
        fun select(index: Int) {
            view = call(request("select").put("turn",greeting).put("index",index)) as JSONObject
        }
        fun value(name: String) = variableFields(view).single { it.name == name }.json
        assertEquals("43",value("信任"))
        assertEquals(2,JSONArray(value("线索")).length())
        val panel = panelState(view).child("variables").toString()
        assertTrue(panel.contains("核对失窃的报时单"))
        assertFalse(panel.contains("三短一长") || panel.contains("第七根"))
        select(1)
        assertTrue(view.str("ec_warning").contains("锁定"))
        assertEquals("40",value("信任"))
        assertEquals(1,JSONArray(value("线索")).length())
        assertEquals(JSONObject.quote("钟楼门前"),value("所在"))
        val history = call(request("ec_history")) as JSONArray
        assertTrue((0 until history.length()).map { history.getJSONObject(it) }.any {
            it.str("source") == "ai" && it.str("message_id") == greeting &&
                it.str("path").endsWith("/姓名") && it.str("reason").contains("锁定")
        })
        select(0)
        assertEquals("43",value("信任"))
        assertEquals(2,JSONArray(value("线索")).length())
        assertEquals("断齿轮",JSONArray(value("线索")).getString(1))
    }

    @Test fun correctionLockAndUndoAcrossNativeBridge() {
        val core = Tavern(":memory:")
        fun call(request: JSONObject) = decode(core.call(request.toString()))
        val ext = obj("variables" to obj("灯火" to 1))
        val card = obj("name" to "林潮","first_mes" to "夜色渐浓。","extensions" to obj("native_tavern" to ext))
        val id = (call(obj("action" to "put","kind" to "card","body" to card)) as JSONObject).str("id")
        var view = call(obj("action" to "create","card" to id)) as JSONObject
        fun request(action: String) = obj("action" to action,"id" to view.child("save").str("id"),
            "revision" to view.child("save").getLong("revision"))
        val field = variableFields(view).single { it.name == "灯火" }
        view = call(request("ec_correct").put("path",field.path).put("value",parseVariable("2"))
            .put("lock",true)) as JSONObject
        assertEquals(2,view.child("world").child("variables").getInt("灯火"))
        assertTrue(view.getBoolean("ec_can_undo"))
        assertTrue(variableFields(view).single { it.name == "灯火" }.userLocked)
        val patch = JSONArray().put(obj("op" to "replace","path" to field.path,"value" to 3))
        assertTrue(runCatching { call(request("script").put("patch",patch)) }.isFailure)
        val history = call(request("ec_history")) as JSONArray
        assertTrue((0 until history.length()).map { history.getJSONObject(it) }.any {
            it.str("source") == "plugin" && it.str("path") == field.path && it.str("reason").isNotBlank()
        })
        view = call(request("ec_correct").put("path",field.path).put("value",2).put("lock",false)) as JSONObject
        assertFalse(variableFields(view).single { it.name == "灯火" }.userLocked)
        view = call(request("ec_undo")) as JSONObject
        assertTrue(variableFields(view).single { it.name == "灯火" }.userLocked)
        view = call(request("ec_undo")) as JSONObject
        assertEquals(1,view.child("world").child("variables").getInt("灯火"))
        assertFalse(view.getBoolean("ec_can_undo"))
    }

    @Test fun correctionsPreserveUnsignedIntegersAfterReopen() {
        val core = Tavern(":memory:")
        fun call(request: JSONObject) = decode(core.call(request.toString()))
        val path = "/entities/账簿/components/计数/编号"
        val counter = obj("version" to 1,"fields" to obj("编号" to obj("type" to "integer")))
        val entities = obj("账簿" to obj("type" to "物品","components" to obj("计数" to obj("编号" to 0))))
        val ext = obj("schemas" to obj("计数" to counter),"variables" to obj("entities" to entities,"记录" to JSONArray()))
        val card = obj("name" to "林潮","extensions" to obj("native_tavern" to ext))
        val id = (call(obj("action" to "put","kind" to "card","body" to card)) as JSONObject).str("id")
        var view = call(obj("action" to "create","card" to id)) as JSONObject
        fun request(action: String) = obj("action" to action,"id" to view.child("save").str("id"),
            "revision" to view.child("save").getLong("revision"))
        val scalar = "18446744073709551615"
        val nested = """[{"编号":9223372036854775808},null]"""
        for ((key, text) in listOf(path to scalar,"/记录" to nested)) {
            view = call(request("ec_correct").put("path",key).put("value",parseVariable(text))) as JSONObject
        }
        view = call(request("open")) as JSONObject
        val fields = variableFields(view).associateBy { it.path }
        assertEquals(scalar,fields.getValue(path).json)
        assertEquals(nested,fields.getValue("/记录").json)
        val variables = view.child("world").child("variables")
        assertEquals(variables.toString(),variables.cloneJson().toString())
        assertEquals(variables.toString(),readJsonObject(variables.toString(2)).toString())
        val history = call(request("ec_history")) as JSONArray
        val corrections = List(history.length()) { history.getJSONObject(it) }
            .filter { it.str("operation") == "correct" }.associateBy { it.str("path") }
        assertEquals(scalar,corrections.getValue(path).get("value").toString())
        assertEquals(nested,corrections.getValue("/记录").get("value").toString())
    }

    @Test fun panelUsesOnlyFilteredVariablesEvenWhenMalformed() {
        val session = obj("world" to obj("variables" to obj("secret" to true)),
            "panel_variables" to obj("public" to 1))
        val filtered = panelState(session).getJSONObject("variables")
        assertEquals(1,filtered.getInt("public"))
        assertFalse(filtered.has("secret"))
        session.remove("panel_variables")
        assertEquals(0,panelState(session).getJSONObject("variables").length())
        for (bad in listOf(JSONObject.NULL,JSONObject(),JSONArray(),"invalid")) {
            session.put("panel_variables",bad)
            assertEquals(0,panelState(session).getJSONObject("variables").length())
        }
    }

    @Test fun fieldsHaveEscapedPathsAndPreserveNullAndMissing() {
        val entity = obj("type" to "NPC","components" to obj("身份~1" to obj("姓名/代号" to "1"),
            "位置" to "码头","物品" to JSONArray().put("票")))
        val schema = obj("version" to 2,"fields" to obj("姓名/代号" to obj("locked" to true),"别名" to obj()))
        val session = obj("world" to obj("variables" to obj("entities" to obj("港/湾" to entity),
            "a~/b" to JSONObject.NULL)), "save" to obj("schemas" to obj("身份~1" to schema)))
        val fields = variableFields(session).associateBy { it.name }
        val name = fields.getValue("姓名/代号")
        assertEquals("/entities/港~1湾/components/身份~01/姓名~1代号",name.path)
        assertTrue(name.rule.getBoolean("locked"))
        assertTrue(name.group.contains("v2"))
        assertEquals("1",parseVariable(name.json))
        assertEquals("",fields.getValue("别名").json)
        assertEquals("/a~0~1b",fields.getValue("a~/b").path)
        assertSame(JSONObject.NULL,parseVariable(fields.getValue("a~/b").json))
        assertEquals("/entities/港~1湾/components/位置",fields.getValue("位置").path)
        assertEquals("码头",parseVariable(fields.getValue("位置").json))
        assertTrue(fields.getValue("物品").detail.contains("仅追加"))
    }

    @Test fun schemaAndUserLocksAreIndependent() {
        val id = obj("type" to "string","policy" to "locked")
        val score = obj("type" to "integer","min" to 0,"max" to 100,"max_delta" to 5)
        val schema = obj("version" to 1,"fields" to obj("id" to id,"score" to score))
        val entity = obj("components" to obj("player" to obj("id" to "A","score" to 45)))
        val session = obj("world" to obj("variables" to obj("entities" to obj("A/B" to entity))),
            "save" to obj("schemas" to obj("player" to schema)),
            "ec_locks" to JSONArray().put("/entities/A~1B/components/player/score"))
        val fields = variableFields(session).associateBy { it.name }
        assertTrue(fields.getValue("id").schemaLocked)
        assertFalse(fields.getValue("id").userLocked)
        val points = fields.getValue("score")
        assertFalse(points.schemaLocked)
        assertTrue(points.userLocked)
        assertTrue(points.detail.contains("最小值 0"))
        assertTrue(points.detail.contains("最大值 100"))
        assertTrue(points.detail.contains("单次变化上限 5"))
    }

    @Test fun correctionsTakeExactlyOneJsonValue() {
        assertEquals(2,parseVariable(" 2 "))
        assertEquals(Long.MIN_VALUE,parseVariable("-9223372036854775808"))
        assertEquals("18446744073709551615",parseVariable("\"18446744073709551615\""))
        assertEquals(false,parseVariable("false"))
        assertEquals("灯塔",(parseVariable("""[{"name":"灯塔"}]""") as JSONArray).getJSONObject(0).getString("name"))
        for (invalid in listOf("","灯塔","1,2","[]]","1 2","null] [42","[1,]","1e999")) {
            assertTrue(invalid,runCatching { parseVariable(invalid) }.isFailure)
        }
    }
}

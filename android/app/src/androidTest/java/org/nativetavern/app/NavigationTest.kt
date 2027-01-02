package org.nativetavern.app

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import uniffi.native_tavern.Tavern

@RunWith(AndroidJUnit4::class)
class NavigationTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()

    @Test fun fiveAreasAreReachableAndRetainTheirSelectionAcrossRotation() {
        assertTrue(ui.activity.application is IsolatedApp)
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        ui.waitUntil(20_000) { !vm.busy }
        for (label in listOf("角色", "故事", "资料", "扩展", "设置")) {
            ui.onNode(hasText(label) and hasClickAction()).performClick().assertIsSelected()
        }
        ui.activityRule.scenario.recreate()
        ui.onNode(hasText("设置") and hasClickAction()).assertIsSelected()
        ui.onNode(hasText("角色") and hasClickAction()).performClick()
        ui.onNode(hasText("角色") and hasClickAction()).assertIsSelected()
    }

    @Test fun storySearchOffersEveryHitAndRestoresQueryAfterReading() {
        assertTrue(ui.activity.application is IsolatedApp)
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        ui.waitUntil(20_000) { !vm.busy }
        ui.runOnIdle { vm.put("card", obj("name" to "搜索角色", "first_mes" to "开场")) }
        ui.waitUntil(20_000) { !vm.busy && vm.entries("card").any { it.title() == "搜索角色" } }
        val card = vm.entries("card").first { it.title() == "搜索角色" }.str("id")
        val lines = listOf(
            obj("character_name" to "搜索角色"),
            obj("is_user" to true, "mes" to "海棠 · 第一处"),
            obj("is_user" to false, "mes" to "海棠 · 第二处"),
            obj("is_user" to true, "mes" to "海棠 · 隐藏内容", "is_hidden" to true)
        ).joinToString("\n")
        val core = Tavern(ui.activity.application.getDatabasePath("tavern.db").path)
        decode(core.call(obj("action" to "import", "kind" to "chat", "name" to "search.jsonl", "card" to card,
            "bytes" to Base64.encodeToString(lines.toByteArray(), Base64.NO_WRAP)).toString()))
        ui.runOnIdle { vm.put("persona", obj("name" to "搜索人设", "description" to "")) }
        ui.waitUntil(20_000) { !vm.busy && vm.library.rows("saves").isNotEmpty() }
        ui.onNode(hasText("故事") and hasClickAction()).performClick()
        ui.onNode(hasSetTextAction()).performTextInput("海棠")
        ui.waitUntil(20_000) { ui.onAllNodesWithText("海棠 · 第一处").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText("海棠 · 第一处").assertExists()
        ui.onNodeWithText("海棠 · 隐藏内容").assertDoesNotExist()
        ui.onNodeWithText("海棠 · 第二处").performScrollTo().performClick()
        ui.waitUntil(20_000) { !vm.busy && vm.chat }
        ui.onNodeWithText("海棠 · 第二处").assertIsDisplayed()
        ui.onNodeWithContentDescription("返回").performClick()
        ui.onNode(hasSetTextAction()).assertTextContains("海棠")
        ui.activityRule.scenario.recreate()
        ui.onNode(hasSetTextAction()).assertTextContains("海棠")
    }

    @Test fun missingCharacterStoryRemainsReadableAndReturnsToStories() {
        assertTrue(ui.activity.application is IsolatedApp)
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        ui.waitUntil(20_000) { !vm.busy }
        ui.runOnIdle { vm.put("card", obj("name" to "缺失测试角色", "first_mes" to "仍然保留的故事正文")) }
        ui.waitUntil(20_000) { !vm.busy && vm.entries("card").any { it.title() == "缺失测试角色" } }
        val card = vm.entries("card").first { it.title() == "缺失测试角色" }.str("id")
        ui.runOnIdle { vm.create(obj("card" to card)) }
        ui.waitUntil(20_000) { !vm.busy && vm.chat }
        // Exercise missing metadata in Compose. The Rust integration test removes
        // the actual card and checks opening; never mix platform and bundled SQLite.
        ui.runOnIdle {
            vm.library = vm.library.cloneJson().put("library", JSONArray(vm.library.rows("library").filter { it.str("id") != card }))
            vm.navigation.showArea(AppArea.Stories)
        }
        ui.onNodeWithText("角色卡已缺失", substring = true).assertExists()
        ui.onNodeWithText("缺失测试角色").performClick()
        ui.waitUntil(20_000) { !vm.busy && vm.chat }
        ui.onNodeWithText("仍然保留的故事正文").assertIsDisplayed()
        ui.onNodeWithContentDescription("返回").performClick()
        ui.onNode(hasText("故事") and hasClickAction()).assertIsSelected()
    }
}

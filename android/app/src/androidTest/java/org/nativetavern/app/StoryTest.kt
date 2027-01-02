package org.nativetavern.app

import android.net.Uri
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.native_tavern.Tavern

/** Seeds source fixtures into an isolated test database. No fixture is bundled in the app APK. */
@RunWith(AndroidJUnit4::class)
class StoryTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()
    // Software emulation can spend tens of seconds loading the tokenizer.
    private val timeout = InstrumentationRegistry.getArguments().getString("storyTimeoutMs")
        ?.toLongOrNull()?.takeIf { it > 0 } ?: 20_000L

    @Before fun installTestFixtures() {
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        ui.waitUntil(timeout) { !vm.busy }
        val core = Tavern(ui.activity.application.getDatabasePath("tavern.db").path)
        val blank = obj("format" to "NativeTavern/1","library" to JSONArray(),"saves" to JSONArray(),
            "events" to JSONObject(),"ec_log" to JSONObject())
        decode(core.call(obj("action" to "restore","backup" to blank).toString()))
        for (kind in listOf("card","book","preset","persona")) {
            vm.put(kind,testFixture("$kind.json"))
            ui.waitUntil(timeout) { !vm.busy && vm.entries(kind).isNotEmpty() }
        }
    }

    @Test fun inspectCancelAndConfirmOnlyTheCheckedBackup() {
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        assertTrue(ui.activity.application is IsolatedApp)
        ui.waitUntil(timeout) { !vm.busy }
        val file = File.createTempFile("restore-", ".json", ui.activity.cacheDir)
        val uri = Uri.fromFile(file)
        fun inspect() {
            ui.runOnIdle { vm.read(uri, "restore") }
            ui.waitUntil(timeout) { !vm.busy }
        }
        try {
            val originalIds = vm.library.rows("saves").map { it.str("id") }
            ui.runOnIdle { vm.export(uri) }
            ui.waitUntil(timeout) { !vm.busy }
            val backup = file.readText()
            assertTrue(vm.notice, backup.contains("NativeTavern/1"))
            ui.runOnIdle {
                val card = vm.entries("card").first { it.title() == "林潮" }
                vm.create(obj("card" to card.str("id")))
            }
            ui.waitUntil(timeout) { !vm.busy && vm.chat }
            val active = vm.save.str("id")
            ui.runOnIdle {
                vm.chat = false
                vm.page = 3
                vm.grant("panel")
                vm.draft = "未发送的草稿"
            }
            file.writeText("{")
            inspect()
            assertNull(vm.restoreSummary)
            assertEquals(active, vm.save.str("id"))
            file.writeText("""{"format":"NativeTavern/1","library":[],"saves":[],"events":{},"ec_log":{}}""")
            inspect()
            ui.onNodeWithText("这份备份不含存档",substring = true).performScrollTo().assertIsDisplayed()
            ui.onNodeWithText("取消").performClick()
            ui.waitForIdle()
            assertNull(vm.restoreSummary)
            assertEquals(active, vm.save.str("id"))
            assertTrue(vm.authorized("panel"))
            assertEquals("未发送的草稿", vm.draft)
            file.writeText(backup)
            inspect()
            ui.activityRule.scenario.recreate()
            ui.onNodeWithText("备份校验通过").assertIsDisplayed()
            assertEquals(originalIds.size, vm.restoreSummary!!.getInt("saves"))
            // The selected document might change while the summary is visible.
            file.writeText("changed")
            ui.onNodeWithText("确认替换").performClick()
            ui.waitUntil(timeout) { !vm.busy && vm.restoreSummary == null && vm.page == 0 }
            assertEquals(originalIds, vm.library.rows("saves").map { it.str("id") })
            assertFalse(vm.save.has("id"))
            assertTrue(vm.draft.isBlank() && vm.grants.isEmpty())
        } finally {
            file.delete()
        }
    }

    @Test fun correctLockAndUndoInWorkbench() {
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        assertTrue(ui.activity.application is IsolatedApp)
        ui.waitUntil(timeout) { !vm.busy }
        ui.runOnIdle {
            val cards = vm.entries("card")
            assertTrue("初始化卡片失败。${vm.notice} $cards",cards.any { it.title() == "林潮" })
            val card = cards.single { it.title() == "林潮" }
            vm.create(obj("card" to card.str("id")))
        }
        ui.waitUntil(timeout) { !vm.busy && vm.chat }
        ui.onNodeWithContentDescription("工作台").performClick()
        ui.onNodeWithText("实体与变量").performScrollTo().performClick()
        ui.onNodeWithText("灯火").performScrollTo().assertIsDisplayed()
        ui.onNodeWithText("纠错").performScrollTo().performClick()
        ui.onNode(hasSetTextAction() and hasAnyAncestor(isDialog())).performTextReplacement("2")
        ui.onNode(isToggleable() and hasAnyAncestor(isDialog())).performScrollTo().performClick()
        ui.onNodeWithText("保存纠错").performClick()
        ui.waitUntil(timeout) { !vm.busy && vm.session.optBoolean("ec_can_undo") }
        assertTrue(variableFields(vm.session).single().userLocked)
        ui.onNodeWithText("2").performScrollTo().assertIsDisplayed()
        ui.onNodeWithText("撤销上次纠错").performScrollTo().performClick()
        ui.onNodeWithText("确认").performClick()
        ui.waitUntil(timeout) { !vm.busy && !vm.session.optBoolean("ec_can_undo") }
        assertFalse(variableFields(vm.session).single().userLocked)
        ui.onNodeWithText("1").performScrollTo().assertIsDisplayed()
        ui.onNodeWithText("变更记录").performScrollTo().performClick()
        ui.waitUntil(timeout) { !vm.busy }
        ui.onNodeWithText("用户 · 撤销纠错").assertIsDisplayed()
        ui.onNodeWithText("只看被拒绝的操作").performClick()
        ui.onNodeWithText("暂无记录。").assertIsDisplayed()
    }

    @Test fun navigateAndPlayOffline() {
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        assertTrue(ui.activity.application is IsolatedApp)
        ui.waitUntil(timeout) { !vm.busy }
        assertTrue(vm.notice, vm.entries("card").isNotEmpty())
        ui.onNode(hasText("角色") and hasClickAction()).performClick()
        ui.onNodeWithText("林潮").performClick()
        ui.onNodeWithText("开启新故事").performScrollTo().assertIsDisplayed().performClick()
        ui.onNodeWithText("确认").performClick()
        ui.waitUntil(timeout) { !vm.busy && vm.chat }
        ui.onNodeWithText("本地演示").assertIsDisplayed()
        ui.onNode(hasSetTextAction()).performTextInput("铜钥匙在哪里？")
        ui.onNodeWithContentDescription("发送").performClick()
        ui.waitUntil(timeout) { !vm.busy && vm.session.child("player").has("铜钥匙") }
        ui.onNodeWithContentDescription("已知世界").performClick()
        ui.onNodeWithText("玩家持有铜钥匙").assertIsDisplayed()
        ui.onNodeWithText("失踪者在北岛修船").assertDoesNotExist()
        ui.onNodeWithText("关闭").performScrollTo().assertIsDisplayed().performClick()
        ui.waitForIdle()
        ui.onNodeWithText("关闭").assertIsNotDisplayed()
        val before = vm.save.getLong("revision")
        ui.onNodeWithText("重新生成").assertIsDisplayed().assertIsEnabled()
            .performSemanticsAction(SemanticsActions.OnClick)
        ui.runOnIdle { assertTrue(vm.notice, vm.busy || vm.save.getLong("revision") > before) }
        ui.waitUntil(timeout) { !vm.busy }
        assertFalse(vm.notice, vm.pending)
        assertEquals(1, vm.save.rows("turns").last().getInt("selected"))
        assertFalse(vm.notice, vm.session.child("player").has("铜钥匙"))
        ui.onNode(hasText("上一条") and isEnabled()).performScrollTo().assertIsDisplayed().performClick()
        ui.waitUntil(timeout) { !vm.busy && vm.session.child("player").has("铜钥匙") }
        ui.onNodeWithContentDescription("工作台").performClick()
        ui.onNodeWithText("预览请求").performScrollTo().assertIsDisplayed().performClick()
        ui.waitUntil(timeout) { !vm.busy && vm.debug.isNotBlank() }
        assertFalse(vm.debug.contains("失踪者在北岛修船"))
        assertTrue(vm.debug.contains("玩家持有铜钥匙"))
        ui.onNodeWithText("回到聊天").performScrollTo().assertIsDisplayed().performClick()
        ui.activityRule.scenario.recreate()
        ui.onNodeWithContentDescription("发送").assertExists()
        ui.onNodeWithContentDescription("返回").performClick()
        ui.onNodeWithText("设置").performClick()
        ui.onNodeWithText("模型连接").assertExists()
    }
}

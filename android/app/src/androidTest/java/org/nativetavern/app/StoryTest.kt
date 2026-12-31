package org.nativetavern.app

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Uses the shipped sample on a fresh emulator. No model credentials or network required. */
@RunWith(AndroidJUnit4::class)
class StoryTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()

    @Test fun navigateAndPlayOffline() {
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        assertTrue(ui.activity.application is IsolatedApp)
        ui.waitUntil(20_000) { !vm.busy }
        assertTrue(vm.notice, vm.entries("card").isNotEmpty())
        ui.onNodeWithText("角色卡").performClick()
        ui.onNodeWithText("林潮").assertExists()
        ui.onNodeWithText("新建存档").performScrollTo().assertIsDisplayed().performClick()
        ui.onNodeWithText("确认").performClick()
        ui.waitUntil(10_000) { !vm.busy && vm.chat }
        ui.onNode(hasSetTextAction()).performTextInput("铜钥匙在哪里？")
        ui.onNodeWithContentDescription("发送").performClick()
        ui.waitUntil(20_000) { !vm.busy && vm.session.child("player").has("铜钥匙") }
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
        ui.waitUntil(20_000) { !vm.busy }
        assertFalse(vm.notice, vm.pending)
        assertEquals(1, vm.save.rows("turns").last().getInt("selected"))
        assertFalse(vm.notice, vm.session.child("player").has("铜钥匙"))
        ui.onNode(hasText("上一条") and isEnabled()).performScrollTo().assertIsDisplayed().performClick()
        ui.waitUntil(20_000) { !vm.busy && vm.session.child("player").has("铜钥匙") }
        ui.onNodeWithContentDescription("工作台").performClick()
        ui.onNodeWithText("预览请求").performScrollTo().assertIsDisplayed().performClick()
        ui.waitUntil(10_000) { !vm.busy && vm.debug.isNotBlank() }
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

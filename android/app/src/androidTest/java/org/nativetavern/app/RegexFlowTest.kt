package org.nativetavern.app

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.json.JSONArray
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class RegexFlowTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()

    @Test fun cardRulesRetainIndividualFlagsAndStoryGroupChoice() {
        assertTrue(ui.activity.application is IsolatedApp)
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        ui.waitUntil(20_000) { !vm.busy }
        val rules = JSONArray().put(obj("scriptName" to "显示花朵", "findRegex" to "/flower/g", "replaceString" to "花朵",
            "placement" to JSONArray().put(2), "markdownOnly" to true, "unknown" to "保留"))
            .put(obj("scriptName" to "禁用花朵", "findRegex" to "/flower/g", "replaceString" to "不能出现",
                "placement" to JSONArray().put(2), "disabled" to true))
        ui.runOnIdle { vm.put("card", obj("name" to "正则测试角色", "first_mes" to "flower", "extensions" to obj("regex_scripts" to rules))) }
        ui.waitUntil(20_000) { !vm.busy && vm.entries("card").any { it.title() == "正则测试角色" } }
        val card = vm.entries("card").first { it.title() == "正则测试角色" }
        ui.runOnIdle { vm.navigation.push(AppRoute.Character(card.str("id"))) }
        ui.onNodeWithText("内嵌正则 · 2 条").performScrollTo().performClick()
        ui.onNodeWithText("显示花朵").assertExists()
        ui.onNodeWithText("禁用花朵").assertExists()
        ui.onNode(hasContentDescription("启用 显示花朵") and isToggleable()).assertIsOn()
        ui.onNode(hasContentDescription("启用 禁用花朵") and isToggleable()).assertIsOff()
        ui.onNodeWithContentDescription("返回").performClick()
        ui.onNodeWithText("开启新故事").performScrollTo().performClick()
        ui.onNode(isToggleable() and hasAnyAncestor(isDialog())).performScrollTo().assertIsOn()
        ui.onNodeWithText("确认").performClick()
        ui.waitUntil(20_000) { !vm.busy && vm.chat }
        assertEquals("花朵", vm.session.getJSONArray("display").getString(0))
        assertEquals("保留", vm.entry(card.str("id")).child("body").child("extensions").rows("regex_scripts").first().str("unknown"))
        ui.runOnIdle { vm.change("configure", obj("compat" to obj("embedded" to false))) }
        ui.waitUntil(20_000) { !vm.busy && !vm.save.child("compat").optBoolean("embedded") }
        ui.runOnIdle { vm.navigation.push(AppRoute.Workbench) }
        ui.onNodeWithText("存档设置").performScrollTo().performClick()
        ui.onNode(isToggleable() and hasAnyAncestor(isDialog())).performScrollTo().assertIsOff()
        ui.onNodeWithText("取消").performClick()
    }
}

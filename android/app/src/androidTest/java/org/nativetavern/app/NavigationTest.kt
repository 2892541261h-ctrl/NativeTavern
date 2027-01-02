package org.nativetavern.app

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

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
}

package org.nativetavern.app

import androidx.activity.compose.setContent
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.lifecycle.ViewModelProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.webkit.WebViewFeature
import org.json.JSONArray
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Exercise the production WebView and helper without a server or any network permission. */
@RunWith(AndroidJUnit4::class)
class PanelTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()

    @Test fun scriptConsentAndOfflineBridge() {
        val vm = ui.runOnIdle { ViewModelProvider(ui.activity)[TavernModel::class.java] }
        ui.waitUntil(20_000) { !vm.busy }
        val card = obj("id" to "panel-test-card","kind" to "card","body" to testFixture("card.json"))
        val ext = card.child("body").data().child("extensions").child("native_tavern")
        // Simulate a user clicking the original panel button after a denied site request.
        ext.put("html",ext.str("html") + """
            <script>
            eventOn("panel_ready", async messages => {
                if (messages.length !== 1 || messages[0].message !== "可见" || getVariables().灯火 !== 1) return;
                if (getVariables().secret !== undefined) return;
                try { await request("https://example.org/"); }
                catch (error) {
                    if (error.message === "未授权") document.querySelectorAll("button")[1].click();
                }
            });
            </script>
        """.trimIndent())
        ui.runOnIdle {
            vm.library = obj("library" to JSONArray().put(card))
            vm.session = obj(
                "save" to obj("id" to "panel-test","card" to card.str("id"),"revision" to 1,
                    "turns" to JSONArray().put(obj("role" to "assistant")).put(obj("hidden" to true))),
                "world" to obj("variables" to ext.child("variables").cloneJson().put("secret",true)),
                "panel_variables" to ext.child("variables"),
                "display" to JSONArray().put("可见").put("不可见")
            )
            ui.activity.setContent { MaterialTheme { Page { ScriptPanel(vm) } } }
        }
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            ui.onNodeWithText("当前 WebView 不支持",substring = true).assertIsDisplayed()
            ui.onNodeWithText("授权运行").assertDoesNotExist()
            assertTrue(vm.draft.isEmpty())
            return
        }
        ui.onNodeWithText("授权运行").performClick()
        ui.onNodeWithText("取消").performClick()
        assertTrue(vm.draft.isEmpty())
        assertTrue(vm.grants.isEmpty())
        ui.onNodeWithText("授权运行").performClick()
        ui.onNodeWithText("确认").performClick()
        ui.waitUntil(25_000) { vm.draft.isNotEmpty() }
        assertEquals("我想看看那枚铜钥匙。",vm.draft)
        assertTrue(vm.grants.single().endsWith("|run"))
        ui.onNodeWithText("允许修改变量").performScrollTo().performClick()
        ui.onNodeWithText("确认").performClick()
        assertTrue(vm.grants.any { it.endsWith("|write") })
        ui.onNodeWithText("撤销变量写入").performScrollTo().performClick()
        assertTrue(vm.grants.single().endsWith("|run"))
        ui.onNodeWithText("停用并撤销全部授权").performScrollTo().performClick()
        ui.onNodeWithText("授权运行").assertExists()
        assertTrue(vm.grants.isEmpty())
    }
}

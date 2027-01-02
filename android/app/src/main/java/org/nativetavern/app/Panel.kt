package org.nativetavern.app

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray
import org.json.JSONObject
import android.annotation.SuppressLint
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.ByteArrayInputStream
import java.net.URI
import java.net.URL
import javax.net.ssl.HttpsURLConnection
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal const val PANEL_ORIGIN = "https://panel.invalid"
internal fun site(url: String): String? {
    if (url.length > 4096 || url.any { it <= ' ' || it == '\\' }) return null
    val u = runCatching { URI(url) }.getOrNull() ?: return null
    val host = u.host?.lowercase() ?: return null
    if (u.scheme != "https" || u.rawUserInfo != null || u.port !in listOf(-1,443) ||
        host.endsWith(".") || !host.matches(Regex("[a-z0-9.-]+[.][a-z]{2,63}")) ||
        host.endsWith(".invalid") || host.endsWith(".local") || host.endsWith(".localhost")) return null
    if (URL(url).host.lowercase() != host) return null
    return "https://$host"
}
internal fun panelState(session: JSONObject, messageId:String = ""): JSONObject {
    val turns = session.child("save").rows("turns")
    val messages = JSONArray()
    turns.forEachIndexed { i,t ->
        if (!t.optBoolean("hidden")) messages.put(obj("role" to t.str("role"),
            "message" to session.getJSONArray("display").getString(i)))
    }
    val index = turns.filterNot { it.optBoolean("hidden") }.indexOfFirst { it.str("id")==messageId }
    return obj("variables" to session.child("panel_variables"),"messages" to messages)
        .apply { if (messageId.isNotEmpty() && index>=0) put("current",index) }
}

internal fun allowedCommand(command: JSONObject, sites: Set<String>): Boolean {
    if (command.has("save") || command.has("id") || command.has("key")) return false
    return when(command.str("action")) {
        "patch" -> command.optJSONArray("patch") != null
        "draft" -> command.str("text").length <= 4096
        "get" -> site(command.str("url"))?.let { it in sites } == true
        else -> false
    }
}

private fun fetch(url: String, sites: Set<String>): String {
    require(site(url)?.let { it in sites } == true)
    val conn = URL(url).openConnection() as HttpsURLConnection
    return try {
        conn.instanceFollowRedirects = false
        conn.connectTimeout = 8000
        conn.readTimeout = 8000
        conn.useCaches = false
        require(conn.responseCode in 200..299)
        conn.inputStream.use { input ->
            val bytes = ByteArray(65537)
            var total = 0
            while (total < bytes.size) {
                val n = input.read(bytes,total,bytes.size-total)
                if (n < 0) break
                total += n
            }
            require(total < bytes.size)
            String(bytes,0,total,Charsets.UTF_8)
        }
    } finally { conn.disconnect() }
}
private fun escaped(value: String) = JSONObject.quote(value).replace("<","\\u003c")
    .replace(">","\\u003e").replace("\u2028","\\u2028").replace("\u2029","\\u2029")

@SuppressLint("SetJavaScriptEnabled")
@Composable
internal fun ScriptPanel(vm: TavernModel, panel: String = panelHtml(vm), messageId:String = "", full:Boolean=false) {
    val ext = vm.card.child("extensions").child("native_tavern")
    val id = vm.save.str("card")
    val saveId = vm.save.str("id")
    val revision = vm.save.optLong("revision")
    val scopeKey = remember(saveId,messageId,panel) {
        val digest = java.security.MessageDigest.getInstance("SHA-256").digest(panel.toByteArray())
        saveId + "|" + messageId + "|" + android.util.Base64.encodeToString(digest,android.util.Base64.NO_WRAP) + "|"
    }
    fun permitted(permission: String) = vm.authorized(scopeKey + permission)
    var approval by remember(scopeKey) { mutableStateOf("") }
    val panelHeight = if (full) androidx.compose.ui.platform.LocalConfiguration.current.screenHeightDp.dp * 0.76f else 320.dp
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val requested = ext.optJSONArray("sites") ?: JSONArray()
    val origins = List(requested.length()) { site(requested.optString(it)) }.filterNotNull().toSet()
    val allowed = origins.filter { permitted(it) }.toSet()
    val enabled = permitted("run")
    Section("互动面板","脚本仅在展开面板时运行。授权仅本次应用会话有效。") {
        if (panel.isBlank()) { Hint("此卡没有可用面板"); return@Section }
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            Hint("当前 WebView 不支持安全消息通道，请更新后重试。"); return@Section
        }
        if (!enabled) { Action("授权运行") { approval = "run" }; return@Section }
        Action("停用并撤销全部授权") { vm.revoke(id) }
        if (permitted("write")) Action("撤销变量写入") {
            vm.grants = vm.grants - (id+"|"+scopeKey+"write")
        } else Action("允许修改变量") { approval = "write" }
        origins.forEach { origin ->
            if (origin in allowed) Action("撤销 $origin") { vm.grants = vm.grants - (id+"|"+scopeKey+origin) }
            else Action("允许 $origin") { approval = origin }
        }
        key(scopeKey,revision,allowed,panel) {
            val state = panelState(vm.session,messageId).put("event",vm.lastEvent).toString()
            val helper = remember { context.assets.open("helper.js").bufferedReader().use { it.readText() } }
            val csp = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; " +
                "img-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'; worker-src 'none'"
            val payload = "<meta charset=utf-8><meta http-equiv=\"Content-Security-Policy\" content=\"$csp\">" +
                "<script>window.__state=JSON.parse(" + escaped(state) + ");" + helper + "</script>" + panel
            val page = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; " +
                "script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-src 'self' about:; base-uri 'none'; form-action 'none'\">" +
                "<style>*{border:0;margin:0}iframe{width:100%;height:100%}</style>" +
                "<iframe sandbox=\"allow-scripts\"></iframe><script>" +
                "const frame=document.querySelector('iframe');" +
                "window.onmessage=e=>{if(e.source===frame.contentWindow&&e.origin==='null'&&typeof e.data==='string')nativePanel.postMessage(e.data)};" +
                "nativePanel.onmessage=e=>frame.contentWindow.postMessage(e.data,'*');" +
                "frame.srcdoc=" + escaped(payload) + ";</script>"
            AndroidView(modifier = Modifier.fillMaxWidth().height(panelHeight),factory = { ctx ->
                WebView(ctx).apply {
                    settings.apply {
                        javaScriptEnabled = true
                        allowFileAccess = false
                        allowContentAccess = false
                        domStorageEnabled = false
                        blockNetworkLoads = true
                        javaScriptCanOpenWindowsAutomatically = false
                        setSupportMultipleWindows(false)
                        mixedContentMode = android.webkit.WebSettings.MIXED_CONTENT_NEVER_ALLOW
                    }
                    webViewClient = object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true
                        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest) =
                            WebResourceResponse("text/plain","UTF-8",ByteArrayInputStream(ByteArray(0)))
                    }
                    WebViewCompat.addWebMessageListener(this,"nativePanel",setOf(PANEL_ORIGIN)) {
                        _, msg, source, main, reply ->
                        val raw = msg.data.orEmpty()
                        if (!main || source.toString().trimEnd('/') != PANEL_ORIGIN || raw.length > 65536 ||
                            vm.save.str("id") != saveId || vm.save.optLong("revision") != revision ||
                            !permitted("run")) return@addWebMessageListener
                        val command = runCatching { JSONObject(raw) }.getOrNull() ?: return@addWebMessageListener
                        val current = allowed.filter { permitted(it) }.toSet()
                        if (!allowedCommand(command,current) || (command.str("action")=="patch" && !permitted("write"))) {
                            scope.launch { vm.recordRuntime("${vm.card.str("name")} · ${command.str("action")} · 未授权或接口尚未支持") }
                            reply.postMessage(obj("request" to command.optLong("request"),"error" to "未授权").toString())
                            return@addWebMessageListener
                        }
                        when (command.str("action")) {
                            "draft" -> { vm.draft = command.str("text"); vm.recordRuntime("${vm.card.str("name")} · 已填写草稿") }
                            "patch" -> vm.change("script",obj("patch" to command.getJSONArray("patch")))
                            "get" -> scope.launch {
                                val url = command.str("url")
                                val response = obj("request" to command.optLong("request"))
                                runCatching { withContext(Dispatchers.IO) { fetch(url,current) } }
                                    .onSuccess { response.put("text",it) }.onFailure { response.put("error","访问失败") }
                                if (vm.save.str("id") == saveId && vm.save.optLong("revision")==revision && permitted("run") && permitted(site(url).orEmpty()))
                                    runCatching { reply.postMessage(response.toString()) }
                            }
                        }
                    }
                    loadDataWithBaseURL("$PANEL_ORIGIN/",page,"text/html","utf-8",null)
                }
            },onReset = null,onRelease = { it.stopLoading(); it.destroy() },update = {})
        }
    }
    if (approval.isNotEmpty()) {
        val target = approval
        val explanation = if (target=="run") "允许此前端读取本存档的可见消息和变量、填写输入框。默认禁止联网及修改变量。"
            else if (target=="write") "允许此前端修改本存档的脚本变量。请仅授权可信脚本。"
            else "允许该卡通过 HTTPS GET 向 $target 传输对话、角色资料和变量。请确认信任该网站。"
        Confirm("授权 · "+vm.card.str("name"),explanation,{ approval = "" }) { vm.grant(scopeKey+target) }
    }
}

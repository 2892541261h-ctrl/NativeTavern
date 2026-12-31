package org.nativetavern.app

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject

@Composable
internal fun ExportControls(vm: TavernModel, item: JSONObject) {
    var report by remember { mutableStateOf(false) }
    val file = item.title().replace('/','_').take(60)+"."+item.str("format").ifBlank { "json" }
    val original = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) {
        if (it != null) vm.exportItem(it,item.str("id"),true)
    }
    val edited = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) {
        if (it != null) vm.exportItem(it,item.str("id"),false)
    }
    if (item.has("format")) {
        Action("原件",!vm.busy) { original.launch(file) }
        Action("报告") { report = true }
    }
    Action("导出",!vm.busy) { edited.launch(file) }
    if (report) AlertDialog(onDismissRequest = { report = false },title = { Text("导入报告") },
        text = { Text(item.getJSONArray("report").let { a -> List(a.length()) { a.optString(it) }.joinToString("\n") },Modifier.verticalScroll(rememberScrollState())) },
        confirmButton = { TextButton(onClick = { report = false }) { Text("关闭") } })
}

internal fun extension(vm:TavernModel,key:String):JSONObject =
    vm.entry(vm.save.child("compat").str(key)).takeIf { it.str("kind")==key }?.child("body") ?: JSONObject()

@Composable
internal fun QuickButtons(vm:TavernModel) {
    val quick = extension(vm,"quick")
    val rows = quick.optJSONArray("qrList") ?: quick.optJSONArray("items") ?: return
    var confirm by remember(vm.save) { mutableStateOf("") }
    repeat(rows.length().coerceAtMost(100)) { i ->
        val entry = rows.optJSONObject(i) ?: return@repeat
        val code = entry.str("message").ifBlank { entry.str("mes") }
        if (code.isNotBlank() && !entry.optBoolean("isHidden")) {
            Action(entry.str("label").ifBlank { code.take(16) },!vm.busy) {
                if (code.startsWith("/")) confirm = code else vm.draft = code
            }
        }
    }
    val code = confirm
    if (code.isNotEmpty()) Confirm("执行快速回复",code,{ confirm = "" }) { vm.command(code) }
}

internal fun panelHtml(vm: TavernModel):String {
    val ext = vm.card.child("extensions")
    val html = ext.child("native_tavern").str("html")
    val extra = extension(vm,"script")
    val scripts = listOf(extra,ext.opt("tavern_helper"),ext.opt("TavernHelper"))
    val parts = mutableListOf(html)
    fun append(value:Any?,depth:Int) {
        if (depth > 12) return
        if (value is org.json.JSONArray) {
            for (index in 0 until value.length()) append(value.opt(index),depth+1)
            return
        }
        if (value !is JSONObject || !value.optBoolean("enabled",true)) return
        if (value.has("children")) append(value.opt("children"),depth+1)
        val rows = value.optJSONArray("scripts") ?: value.optJSONArray("items")
        if (rows != null) append(rows,depth+1)
        else {
            val content = value.str("content")
            if (content.isNotBlank()) parts.add(if (content.trimStart().startsWith("<")) content else "<script>$content</script>")
        }
    }
    scripts.forEach { append(it,0) }
    return parts.joinToString("\n")
}

internal fun messagePreview(text:String):String {
    val content = if (fenced.containsMatchIn(text)) fenced.replaceFirst(text,"").trim() else ""
    return listOf(content, "互动前端 · 点击查看源码").filter { it.isNotBlank() }.joinToString("\n")
}

private val fenced = Regex("(?is)```html\\s*([\\s\\S]*?)```")
internal fun messageHtml(text:String):String {
    return fenced.find(text)?.groupValues?.get(1) ?: text.takeIf {
        it.trimStart().startsWith("<") && (it.contains("<html",true) || it.contains("<script",true) || it.contains("<div",true))
    }.orEmpty()
}

@Composable
internal fun InlinePanel(vm:TavernModel,html:String,id:String) {
    var mode by remember(id,html) { mutableIntStateOf(0) }
    Tools {
        Action(if (mode==1) "收起前端" else "显示前端") { mode = if (mode==1) 0 else 1 }
        Action("全屏") { mode=2 }
    }
    if (mode==1) ScriptPanel(vm,html,id)
    if (mode==2) androidx.compose.ui.window.Dialog(onDismissRequest = { mode=0 },
        properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth=false)) {
        Surface(Modifier.fillMaxSize()) {
            Column(Modifier.verticalScroll(rememberScrollState()).padding(12.dp)) {
                Action("退出全屏") { mode=0 }
                ScriptPanel(vm,html,id,true)
            }
        }
    }
}

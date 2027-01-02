package org.nativetavern.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import org.json.JSONArray
import org.json.JSONObject

internal data class CardScript(val path: String, val body: JSONObject, val enabled: Boolean)

internal fun cardScripts(card: JSONObject): List<CardScript> {
    val ext = card.child("body").data().child("extensions")
    val result = mutableListOf<CardScript>()
    fun visit(value: Any?, path: String, inherited: Boolean, depth: Int) {
        if (depth > 12) return
        if (value is JSONArray) { repeat(value.length()) { visit(value.opt(it), "$path/${it + 1}", inherited, depth + 1) }; return }
        if (value !is JSONObject) return
        val enabled = inherited && value.optBoolean("enabled", true)
        val name = value.str("name").ifBlank { value.str("label").ifBlank { path.substringAfterLast('/') } }
        val here = "$path/$name"
        if (value.str("content").isNotBlank()) result.add(CardScript(here, value, enabled))
        for (key in listOf("children", "scripts", "items")) visit(value.opt(key), here, enabled, depth + 1)
    }
    visit(ext.opt("tavern_helper"), "酒馆助手", true, 0)
    visit(ext.opt("TavernHelper"), "TavernHelper", true, 0)
    val native = ext.child("native_tavern").str("html")
    if (native.isNotBlank()) result.add(CardScript("NativeTavern/互动面板", obj("name" to "互动面板", "content" to native), true))
    return result
}

@Composable
internal fun ExtensionsScreen(vm: TavernModel) {
    val browse = vm.navigation.extensions
    val tabs = listOf("script" to "助手脚本", "quick" to "快捷回复", "grants" to "授权管理")
    val kind = browse.category.takeIf { key -> tabs.any { it.first == key } || key == "macro" } ?: "script"
    var source by remember { mutableStateOf<CardScript?>(null) }
    Column {
        DestinationHeader("扩展", "脚本与快捷回复，各有所属") {
            if (kind != "grants") {
                ImportButton(vm, kind)
                FilledIconButton(onClick = { vm.editDocument(kind, obj("body" to newDocument(kind))) }) { Icon(Icons.Outlined.Add, "新建扩展") }
            }
        }
        CategoryTabs(tabs, if (kind == "macro") "quick" else kind) { browse.category = it; browse.listIndex = 0; browse.listOffset = 0 }
        LazyColumn(Modifier.fillMaxSize(), state = rememberBrowseListState(browse), contentPadding = PaddingValues(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (kind == "grants") {
                item { Text("本次应用会话", style = MaterialTheme.typography.titleMedium); Hint("授权与角色、故事、面板内容绑定，应用会话结束后失效。") }
                if (vm.grants.isEmpty()) item { EmptyState("当前没有授权", "脚本需要在故事面板中由你确认后运行。") }
                items(vm.grants.toList()) { grant ->
                    val parts = grant.split('|')
                    Section(vm.entry(parts.firstOrNull().orEmpty()).title().ifBlank { "角色面板" }, when (parts.lastOrNull()) {
                        "run" -> "读取可见上下文、填写草稿"; "write" -> "变量写入"; else -> "联网 · ${parts.lastOrNull().orEmpty()}"
                    }) {
                        Hint("故事 · ${vm.library.rows("saves").firstOrNull { it.str("id") == parts.getOrNull(1) }?.str("name").orEmpty().ifBlank { "已关联存档" }}")
                        Action("撤销此项") { vm.grants = vm.grants - grant }
                    }
                }
                item { Action("撤销全部脚本权限", vm.grants.isNotEmpty()) { vm.grants = emptySet() } }
            } else {
                item {
                    ScreenSearch(browse.query, "搜索扩展名称") { browse.query = it }
                    if (kind in listOf("quick", "macro")) Tools {
                        FilterChip(kind == "quick", { browse.category = "quick" }, label = { Text("快捷回复") })
                        FilterChip(kind == "macro", { browse.category = "macro" }, label = { Text("自定义宏") })
                    }
                }
                if (kind == "script") {
                    item {
                        Picker("角色范围", listOf("" to "全部角色") + vm.entries("card").map { it.str("id") to it.title() }, browse.characterId) { browse.characterId = it }
                        Hint("酒馆助手接口仍在逐项适配。已识别不等于已运行；源码只在获准的故事面板中执行。")
                    }
                    vm.entries("card").filter { browse.characterId.isBlank() || it.str("id") == browse.characterId }.forEach { card ->
                        val scripts = cardScripts(card).filter { (it.path + it.body.str("name")).contains(browse.query, true) }
                        if (scripts.isNotEmpty()) item(key = "card:${card.str("id")}") { Text("随卡 · ${card.title()}", style = MaterialTheme.typography.titleMedium) }
                        scripts.forEachIndexed { index, script ->
                            item(key = "${card.str("id")}:$index") {
                                Section(script.body.str("name").ifBlank { "助手脚本" }, "${script.path} · ${if (script.enabled) "已识别，运行需授权" else "已停用"}") {
                                    Tools {
                                        Action("查看源码") { source = script }
                                        Action("查看角色") { vm.navigation.push(AppRoute.Character(card.str("id"))) }
                                    }
                                }
                            }
                        }
                    }
                }
                val standalone = vm.entries(kind).filter { it.title().contains(browse.query, true) }
                if (standalone.isNotEmpty()) item { Text("独立扩展 · ${standalone.size}", style = MaterialTheme.typography.titleMedium) }
                items(standalone, key = { it.str("id") }) { item ->
                    ContentRow(item.title(), documentSummary(kind, item.child("body")), "独立扩展 · 在故事设置中选择") { vm.editDocument(kind, item) }
                }
                item {
                    if (vm.save.has("id")) {
                        ContentRow("当前故事 · ${vm.save.str("name")}", "查看面板、授权和当前运行结果", "故事运行环境") {
                            vm.navigation.workbenchTab = 4; vm.navigation.push(AppRoute.Workbench)
                        }
                    } else Hint("打开一个故事后，可在工作台查看面板与运行结果。")
                }
                item {
                    Section("当前运行记录", "记录来自本次会话，不代表已完成所有酒馆助手接口适配。") {
                        Hint(vm.lastEvent.ifBlank { "还没有运行事件" })
                        if (vm.phase.isNotBlank()) Text(vm.phase)
                        vm.runtimeNotes.forEach { SelectionContainer { Text(it, style = MaterialTheme.typography.bodySmall) } }
                    }
                }
            }
        }
    }
    source?.let { script ->
        Dialog(onDismissRequest = { source = null }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Surface(Modifier.fillMaxSize().systemBarsPadding()) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("脚本源码", style = MaterialTheme.typography.titleLarge)
                    Hint(script.path)
                    Hint("随卡源码在角色卡高级 JSON 中修改。此处只查看。")
                    DocumentEditor(script.body.str("content"), Modifier.weight(1f).fillMaxWidth()) { editor ->
                        editor.keyListener = null; editor.setTextIsSelectable(true)
                    }
                    Action("关闭") { source = null }
                }
            }
        }
    }
}

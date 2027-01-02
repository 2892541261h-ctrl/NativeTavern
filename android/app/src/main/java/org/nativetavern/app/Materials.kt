package org.nativetavern.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject

internal val materialKinds = listOf("persona" to "人设", "book" to "世界书", "preset" to "预设", "regex" to "正则")
internal fun newDocument(kind: String): JSONObject = when (kind) {
    "persona" -> obj("name" to "新人设", "description" to "")
    "book" -> obj("name" to "新世界书", "entries" to JSONArray())
    "preset" -> obj("name" to "新预设", "prompts" to JSONArray())
    "regex" -> obj("scriptName" to "新正则", "findRegex" to "", "replaceString" to "", "placement" to JSONArray().put(2), "markdownOnly" to true)
    "script" -> obj("name" to "新脚本", "content" to "", "enabled" to true)
    "quick" -> obj("name" to "新快捷回复", "qrList" to JSONArray())
    else -> obj("name" to "新宏", "macros" to JSONObject())
}

internal fun documentSummary(kind: String, body: JSONObject): String = when (kind) {
    "book" -> "${when (val entries = body.opt("entries")) { is JSONArray -> entries.length(); is JSONObject -> entries.length(); else -> 0 }} 条目"
    "preset" -> "${body.optJSONArray("prompts")?.length() ?: body.optJSONArray("modules")?.length() ?: 0} 个提示词模块"
    "regex" -> if (body.has("items")) "${body.rows("items").size} 条规则" else regexSummary(body)
    "script" -> if (body.optBoolean("enabled", true) && !body.optBoolean("disabled")) "已启用 · 运行前需授权" else "已停用"
    "quick" -> "${body.optJSONArray("qrList")?.length() ?: body.rows("items").size} 条快捷回复 · 手动执行"
    "macro" -> "${body.child("macros").length()} 个自定义宏"
    else -> body.str("description")
}

@Composable
@OptIn(ExperimentalMaterial3Api::class)
internal fun CategoryTabs(choices: List<Pair<String, String>>, current: String, select: (String) -> Unit) {
    SecondaryTabRow(selectedTabIndex = choices.indexOfFirst { it.first == current }.coerceAtLeast(0), containerColor = MaterialTheme.colorScheme.background) {
        choices.forEach { (key, label) -> Tab(current == key, { select(key) }, text = { Text(label) }) }
    }
}

@Composable
internal fun MaterialsScreen(vm: TavernModel) {
    val browse = vm.navigation.materials
    val kind = browse.category.takeIf { key -> materialKinds.any { it.first == key } } ?: "book"
    val label = materialKinds.first { it.first == kind }.second
    val rows = vm.entries(kind).filter { (it.title() + it.child("body").editorFields().toString()).contains(browse.query, true) }
    val cards = vm.entries("card").filter { card ->
        val data = card.child("body").data()
        (if (kind == "book") data.child("character_book").length() > 0 else kind == "regex" && data.child("extensions").rows("regex_scripts").isNotEmpty()) &&
            (card.title() + data.child(if (kind == "book") "character_book" else "extensions").toString()).contains(browse.query, true)
    }
    Column {
        DestinationHeader("资料", "故事会用到的底稿") {
            ImportButton(vm, kind)
            FilledIconButton(onClick = { vm.editDocument(kind, obj("body" to newDocument(kind))) }, enabled = !vm.busy) { Icon(Icons.Outlined.Add, "新建$label") }
        }
        CategoryTabs(materialKinds, kind) { browse.category = it; browse.listIndex = 0; browse.listOffset = 0 }
        LazyColumn(Modifier.fillMaxSize(), state = rememberBrowseListState(browse), contentPadding = PaddingValues(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item { ScreenSearch(browse.query, "搜索${label}名称、内容") { browse.query = it } }
            if (rows.isNotEmpty()) item { Text("独立资料 · ${rows.size}", style = MaterialTheme.typography.titleMedium) }
            items(rows, key = { it.str("id") }) { row ->
                ContentRow(row.title(), documentSummary(kind, row.child("body")), "独立资料") { vm.editDocument(kind, row) }
            }
            if (cards.isNotEmpty()) item { Text("随角色卡 · ${cards.size}", style = MaterialTheme.typography.titleMedium) }
            items(cards, key = { "card:" + it.str("id") }) { card ->
                ContentRow(if (kind == "book") card.child("body").data().child("character_book").str("name").ifBlank { card.title() + "的世界书" } else card.title() + "的内嵌正则",
                    "与角色卡一起保存，修改会影响使用这张卡的故事", "来源 · ${card.title()}") {
                    vm.navigation.push(if (kind == "book") AppRoute.EmbeddedBook(card.str("id")) else AppRoute.EmbeddedRegex(card.str("id")))
                }
            }
            if (rows.isEmpty() && cards.isEmpty()) item {
                EmptyState("还没有${label}", "导入已有文件，或创建一份属于你的资料。")
            }
        }
    }
}

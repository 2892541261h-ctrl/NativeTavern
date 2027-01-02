package org.nativetavern.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject

internal fun regexSummary(rule: JSONObject): String {
    val stages = rule.str("stage").ifBlank {
        val placements = rule.optJSONArray("placement")
        if (placements == null || placements.length() == 0) "全部阶段" else List(placements.length()) {
            when (placements.optInt(it)) { 1 -> "用户输入"; 2 -> "角色输出"; 3 -> "命令"; 5 -> "世界书"; 6 -> "推理"; else -> "其他阶段" }
        }.joinToString("、")
    }
    return stages + " · " + when {
        rule.optBoolean("markdownOnly") && rule.optBoolean("promptOnly") -> "显示与提示词"
        rule.optBoolean("markdownOnly") -> "仅显示"
        rule.optBoolean("promptOnly") -> "仅提示词"
        else -> "按执行阶段处理"
    } + if (rule.optBoolean("disabled") || !rule.optBoolean("enabled", true)) " · 已关闭" else " · 已开启"
}

@Composable
internal fun EmbeddedRegexScreen(vm: TavernModel, cardId: String) {
    val card = vm.entry(cardId)
    val rules = card.child("body").data().child("extensions").rows("regex_scripts")
    var edit by remember(cardId) { mutableStateOf<Int?>(null) }
    var pending by remember(cardId) { mutableStateOf<Pair<Int, JSONObject>?>(null) }
    fun save(index: Int, rule: JSONObject) {
        val body = card.child("body").editorFields().cloneJson().withEditorAvatar(card.child("body"))
        val data = body.data()
        val ext = data.child("extensions")
        val updated = JSONArray(rules.mapIndexed { i, old -> if (i == index) rule else old })
        ext.put("regex_scripts", updated); data.put("extensions", ext)
        vm.put("card", body, cardId)
    }
    Column {
        DestinationHeader("内嵌正则", card.title(), { vm.navigation.back() })
        LazyColumn(contentPadding = PaddingValues(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item { Hint("规则保存在角色卡中，修改会影响使用该卡当前规则的故事。故事设置控制整组加载，单条规则仍遵守下方开关。") }
            if (rules.isEmpty()) item { EmptyState("这张卡没有内嵌正则", "导入时会自动读取角色卡中的 regex_scripts。") }
            itemsIndexed(rules) { index, rule ->
                val name = rule.str("scriptName").ifBlank { rule.str("name").ifBlank { "规则 ${index + 1}" } }
                Section(name, regexSummary(rule)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("启用规则", Modifier.weight(1f))
                        Switch(!rule.optBoolean("disabled") && rule.optBoolean("enabled", true), { enabled ->
                            val changed = rule.cloneJson().put("disabled", !enabled)
                            if (changed.has("enabled")) changed.put("enabled", enabled)
                            pending = index to changed
                        }, enabled = !vm.busy, modifier = Modifier.semantics { contentDescription = "启用 $name" })
                    }
                    Text(rule.str("findRegex").ifBlank { rule.str("find") }, maxLines = 3, style = MaterialTheme.typography.bodySmall)
                    Action("编辑规则", !vm.busy) { edit = index }
                }
            }
        }
    }
    pending?.let { (index, rule) ->
        Confirm("修改角色卡规则", "此修改会保存到「${card.title()}」，影响使用该卡当前规则的故事。", { pending = null }) { save(index, rule) }
    }
    edit?.let { index ->
        ObjectEditor("编辑内嵌正则", rules[index], { edit = null }, { rule -> pending = index to rule },
            validate = { vm.validateRegex(it) }) { RegexFields(it) }
    }
}

@Composable
internal fun EmbeddedBookEditor(vm: TavernModel, cardId: String, dismiss: () -> Unit) {
    val card = vm.entry(cardId)
    val old = card.child("body").data().child("character_book").takeIf { it.length() > 0 }
        ?: obj("name" to "内嵌世界书", "entries" to JSONArray())
    ObjectEditor("内嵌世界书 · ${card.title()}", old, dismiss, { book ->
        val body = card.child("body").editorFields().cloneJson().withEditorAvatar(card.child("body"))
        body.data().put("character_book", book)
        vm.put("card", body, cardId)
    }) {
        Hint("保存在角色卡中，修改会影响使用这张卡的故事。")
        BookFields(it)
    }
}

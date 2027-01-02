package org.nativetavern.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import org.json.JSONArray
import org.json.JSONObject
import java.text.DateFormat
import java.util.Date

internal data class VariableField(
    val group: String,
    val name: String,
    val path: String,
    val value: Any?,
    val rule: JSONObject,
    val userLocked: Boolean
) {
    val schemaLocked = rule.optBoolean("locked") || rule.str("policy") == "locked"
    val detail = buildList {
        if (rule.str("type").isNotBlank()) add(rule.str("type"))
        if (schemaLocked) add("规则锁定")
        if (userLocked) add("用户锁定")
        if (value is JSONArray || rule.str("type") == "array" || rule.str("policy") == "append") add("仅追加")
        if (rule.str("policy") == "increment") add("仅递增")
        if (!rule.isNull("min")) add("最小值 " + rule.str("min"))
        if (!rule.isNull("max")) add("最大值 " + rule.str("max"))
        if (!rule.isNull("max_delta")) add("单次变化上限 " + rule.str("max_delta"))
        rule.optJSONArray("enum")?.let { add("可选值 $it") }
        rule.optJSONArray("visibility")?.let { actors ->
            val names = List(actors.length()) { actors.getString(it) }
            add(when {
                names.isEmpty() -> "仅幕后可见"
                "*" in names -> "全部可见"
                else -> "可见范围 " + names.joinToString("、")
            })
        }
    }.joinToString(" · ")
    val json: String get() = when (value) {
        null -> ""
        is String -> JSONObject.quote(value)
        else -> value.toString()
    }
}

private fun pointer(vararg parts: String) = parts.joinToString("/", prefix = "/") {
    it.replace("~","~0").replace("/","~1")
}

internal fun variableFields(session: JSONObject): List<VariableField> = buildList {
    val variables = session.child("world").child("variables")
    val schemas = session.child("save").child("schemas")
    val locks = session.optJSONArray("ec_locks") ?: JSONArray()
    val locked = (0 until locks.length()).map { locks.getString(it) }.toSet()
    val entities = variables.child("entities")
    for (id in entities.keys()) {
        val entity = entities.child(id)
        val parts = entity.child("components")
        for (component in parts.keys()) {
            val values = parts.optJSONObject(component)
            val schema = schemas.child(component)
            val rules = schema.child("fields")
            val group = listOf(id,entity.str("type"),component,
                schema.str("version").let { if (it.isBlank()) "" else "v$it" }
            ).filter(String::isNotBlank).joinToString(" · ")
            if (values == null) {
                // Legacy cards may use the component itself as the value.
                val path = pointer("entities",id,"components",component)
                add(VariableField(group,component,path,parts.get(component),JSONObject(),path in locked))
                continue
            }
            val names = values.keys().asSequence().toSet() + rules.keys().asSequence()
            for (field in names) {
                val path = pointer("entities",id,"components",component,field)
                add(VariableField(group,field,path,values.opt(field),rules.child(field),path in locked))
            }
        }
    }
    for (name in variables.keys()) if (name != "entities") {
        val path = pointer(name)
        add(VariableField("脚本变量",name,path,variables.get(name),JSONObject(),path in locked))
    }
}

@Composable
internal fun VariableWorkbench(vm: TavernModel) {
    val fields = remember(vm.session) { variableFields(vm.session) }
    var edit by remember { mutableStateOf<VariableField?>(null) }
    var history by remember { mutableStateOf<JSONArray?>(null) }
    var undo by remember { mutableStateOf(false) }
    var filter by remember { mutableStateOf("") }
    val writable = !vm.busy && !vm.pending
    Section("实体与变量","用户纠错会保留原记录。可查看本存档的变更来源和拒绝原因。") {
        Tools {
            Action("变更记录",!vm.busy) { vm.variableHistory { history = it } }
            Action("撤销上次纠错",writable && vm.session.optBoolean("ec_can_undo")) { undo = true }
        }
        if (vm.pending) Hint("完成推演后可纠错。")
        if (fields.isEmpty()) Hint("当前存档尚无变量。")
        else {
            Field("搜索实体、组件或字段",filter) { filter = it }
            val visible = remember(fields,filter) {
                fields.filter { it.group.contains(filter,true) || it.name.contains(filter,true) }
                    .groupBy { it.group }
            }
            if (visible.isEmpty()) Hint("没有匹配的字段。")
            visible.forEach { (group,items) ->
                HorizontalDivider()
                Text(group,style = MaterialTheme.typography.titleSmall)
                items.forEach { field ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(field.name,style = MaterialTheme.typography.labelLarge)
                            Text(if (field.value == null) "未设置" else field.json,
                                maxLines = 3,overflow = TextOverflow.Ellipsis)
                            if (field.detail.isNotEmpty()) Hint(field.detail)
                        }
                        TextButton(onClick = { edit = field },enabled = writable) { Text("纠错") }
                    }
                }
            }
        }
    }
    edit?.let { field ->
        CorrectionDialog(field,{ edit = null }) { value,lock ->
            vm.change("ec_correct",obj("path" to field.path,"value" to value,"lock" to lock))
            edit = null
        }
    }
    if (undo) Confirm("撤销上次纠错","将撤销当前分支最近一次有效的用户纠错，保留历史记录。",{ undo = false }) {
        vm.change("ec_undo")
    }
    history?.let { VariableHistory(it) { history = null } }
}

@Composable
private fun CorrectionDialog(field: VariableField,dismiss: () -> Unit,save: (Any,Boolean) -> Unit) {
    var text by remember(field) { mutableStateOf(field.json) }
    var lock by remember(field) { mutableStateOf(field.userLocked) }
    var error by remember { mutableStateOf(false) }
    AlertDialog(onDismissRequest = dismiss,title = { Text("纠错 · " + field.name,maxLines = 2) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()),verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Hint(field.group)
                if (field.detail.isNotEmpty()) Hint(field.detail)
                Field("JSON 值",text) { text = it; error = false }
                Hint("字符串请保留双引号，例如 \"灯塔\"。数字和布尔值可直接填写。")
                if (error) Text("请填写单个有效的 JSON 值",color = MaterialTheme.colorScheme.error)
                if (!field.schemaLocked || field.userLocked) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("用户锁定",Modifier.weight(1f))
                        Switch(checked = lock,onCheckedChange = { lock = it })
                    }
                }
                if (field.schemaLocked) Hint("字段规则禁止 AI 和插件改写，解除用户锁也不会改变该规则。")
                else if (field.userLocked && !lock) Hint("保存后解除用户锁，AI 和插件可按字段规则继续更新。")
            }
        },
        confirmButton = {
            Button(onClick = {
                val value = runCatching { parseVariable(text) }.getOrNull()
                if (value == null) error = true else save(value,lock)
            }) { Text("保存纠错") }
        },
        dismissButton = { TextButton(onClick = dismiss) { Text("取消") } })
}

private val sources = mapOf(
    "ai" to "AI", "user" to "用户", "plugin" to "插件", "command" to "命令",
    "system" to "系统", "card" to "角色卡"
)
private val operations = mapOf(
    "initial" to "初始值", "add" to "写入", "replace" to "替换", "remove" to "移除",
    "test" to "比较", "copy" to "复制", "move" to "移动", "undo" to "撤销纠错",
    "correct" to "纠错", "reject" to "拒绝", "select" to "切换候选", "regenerate" to "重新生成",
    "continue" to "续写", "delete" to "删除消息", "edit" to "编辑消息", "hide" to "切换隐藏",
    "branch" to "分支", "rollback" to "回溯", "migration" to "迁移", "memory" to "修改记忆"
)

@Composable
private fun VariableHistory(records: JSONArray,dismiss: () -> Unit) {
    var rejected by remember { mutableStateOf(false) }
    val entries = remember(records,rejected) {
        (0 until records.length()).map { records.getJSONObject(it) }
            .filter { !rejected || it.str("reason").isNotBlank() }
    }
    val dates = remember { DateFormat.getDateTimeInstance(DateFormat.SHORT,DateFormat.MEDIUM) }
    AlertDialog(onDismissRequest = dismiss,title = { Text("变量变更记录") },
        text = {
            Column {
                FilterChip(selected = rejected,onClick = { rejected = !rejected },label = { Text("只看被拒绝的操作") })
                if (entries.isEmpty()) Hint("暂无记录。")
                LazyColumn {
                    items(entries.size) { i ->
                        val item = entries[i]
                        val reason = item.str("reason")
                        HorizontalDivider(Modifier.padding(vertical = 8.dp))
                        val source = item.str("source")
                        val operation = item.str("operation")
                        Text((sources[source] ?: source)+" · "+(operations[operation] ?: operation),
                            style = MaterialTheme.typography.titleSmall)
                        if (reason.isNotEmpty()) Text("已拒绝 · $reason",color = MaterialTheme.colorScheme.error)
                        SelectionContainer {
                            Column {
                                if (item.str("path").isNotEmpty()) Text(item.str("path"))
                                if (item.str("from").isNotEmpty()) Hint("来自 "+item.str("from"))
                                if (!item.isNull("value") || operation in listOf("add","replace","correct","test"))
                                    Text(item.get("value").let { if (it is String) JSONObject.quote(it) else it.toString() })
                                Hint(dates.format(Date(item.optLong("time") * 1000L))+" · 版本 "+item.str("revision")+" #"+item.str("sequence"))
                                for ((key,label) in listOf("branch_id" to "分支","message_id" to "消息","variant_id" to "候选",
                                    "schema_version" to "组件版本","transaction_id" to "事务")) {
                                    if (item.str(key).isNotEmpty()) Hint(label+" "+item.str(key))
                                }
                            }
                        }
                    }
                }
            }
        },confirmButton = { TextButton(onClick = dismiss) { Text("关闭") } })
}

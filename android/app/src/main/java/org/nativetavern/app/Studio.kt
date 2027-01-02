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
import androidx.compose.foundation.text.selection.SelectionContainer

@Composable
internal fun Studio(vm: TavernModel) {
    val save = vm.save
    val world = vm.session.child("world")
    var options by remember { mutableStateOf(false) }
    var history by remember { mutableStateOf<JSONArray?>(null) }
    var correction by remember { mutableStateOf<JSONObject?>(null) }
    var memory by remember { mutableStateOf<JSONObject?>(null) }
    var fact by remember { mutableStateOf<JSONObject?>(null) }
    var components by remember(vm.session) { mutableStateOf("") }
    var tab by remember { mutableIntStateOf(0) }
    Page {
        if (save.has("id")) {
            Section(save.str("name"),"当前存档 · 版本 " + save.optLong("revision")) {
                Tools {
                    Button(onClick = { vm.chat = true; vm.page = 0 }) { Text("回到聊天") }
                    Action("存档设置") { options = true }
                    Action("历史版本") { vm.revisions { history = it } }
                }
                Tools {
                    listOf("上下文","时间线","世界状态","实体与变量","互动面板").forEachIndexed { i,label ->
                        FilterChip(tab == i,{ tab = i },label = { Text(label) })
                    }
                }
            }
            when (tab) {
                0 -> Section("提示词调试","预览包含未发送的草稿。下方显示实际请求、模块用量与分词器、触发原因、记忆来源和裁剪内容。") {
                    Action("预览请求") { vm.preview() }
                    if (vm.debug.isNotBlank()) SelectionContainer { Text(vm.debug,fontSize = 13.sp) }
                }
                1 -> Section("情节与关系","点击记忆可纠错、锁定、禁用或调整知情范围。来源编号对应原始消息。") {
                    save.rows("turns").asReversed().forEach { t ->
                        val id = t.str("id")
                        Hint(id + if (t.optBoolean("hidden")) " · 隐藏" else "")
                        Text(t.selected(),maxLines = 3)
                        t.child("delta").rows("memories").forEachIndexed { i,m ->
                            TextButton(onClick = { memory = obj("turn" to id,"index" to i,"value" to m) }) {
                                Text(m.str("time")+" · "+m.str("kind")+" · "+m.str("text")+
                                    if (m.optBoolean("disabled")) "（禁用）" else if (m.optBoolean("locked")) "（锁定）" else "")
                            }
                        }
                        val facts = t.child("delta").child("facts")
                        facts.keys().forEach { key -> Hint(key+" · "+facts.child(key).str("text")) }
                        if (!t.optBoolean("hidden")) Action("在此修正状态") { correction = t }
                        HorizontalDivider()
                    }
                }
                2 -> Section("完整世界 · 含幕后事件","每条事实显示来源消息和知情范围。聊天抽屉只展示玩家已知信息。") {
                    val facts = world.child("facts")
                    facts.keys().forEach { name ->
                        val source = facts.getJSONArray(name)
                        val value = source.getJSONObject(1)
                        Text(name+" · "+value.str("kind"),fontWeight = FontWeight.Bold)
                        Text(value.str("text"))
                        Hint("来源 "+source.getString(0)+"\n知情者 "+value.getJSONArray("known").join(" · "))
                        if (value.optBoolean("disabled")) Hint("已禁用")
                        if (value.optBoolean("locked")) Hint("已锁定")
                        Action("修正当前事实",save.rows("turns").any { !it.optBoolean("hidden") }) {
                            fact = obj("key" to name,"value" to value)
                        }
                        HorizontalDivider()
                    }
                    Action("新增事实",save.rows("turns").any { !it.optBoolean("hidden") }) {
                        fact = obj("key" to "","value" to obj("kind" to "事件","text" to "","known" to JSONArray()))
                    }
                    Action("管理变量与查看记录") { tab = 3 }
                    Action("查看实体与组件") { vm.showComponents { components = it } }
                    if (components.isNotBlank()) SelectionContainer { Text(components,fontSize = 13.sp) }
                    Text("脚本变量",fontWeight = FontWeight.Bold)
                    SelectionContainer { Text(world.child("variables").toString(2)) }
                }
                3 -> key(vm.session) { VariableWorkbench(vm) }
                4 -> ScriptPanel(vm)
            }
        } else Hint("打开一个会话，即可调试上下文和管理世界状态。")
        Section("酒馆扩展与迁移","导入后在存档设置里选择。快速回复和命令只在点击后执行，发送前可编辑。") {
            if (save.has("id")) Tools { Text("JSONL 导入为当前角色的新存档"); ImportButton(vm,"chat") }
            for ((kind,label) in listOf("regex" to "正则脚本","macro" to "自定义宏","quick" to "快速回复","script" to "助手脚本","chat" to "历史文件")) {
                if (kind != "chat") Tools { Text(label); ImportButton(vm,kind) }
                vm.entries(kind).forEach { entry -> Tools { Text(entry.title()); ExportControls(vm,entry) } }
            }
        }
        Collection(vm,"preset","提示词预设与正则",obj("name" to "新预设","budget" to 8192,"temperature" to 0.85,
            "modules" to JSONArray(listOf("rules","character","persona","world","memory","lore","history","post")
                .map { obj("key" to it,"enabled" to true,"role" to "system","depth" to 0) }),
            "regex" to JSONArray()))
        Collection(vm,"book","世界书",obj("name" to "新世界书","entries" to JSONArray()
            .put(obj("keys" to JSONArray().put("灯塔"),"content" to "灯塔每晚亮起。"))))
    }
    if (options) Options(vm,null) { options = false }
    history?.let { versions ->
        AlertDialog(onDismissRequest = { history = null },title = { Text("恢复历史版本") },text = {
            LazyColumn {
                items(versions.length()) { i ->
                    val row = versions.getJSONObject(i)
                    TextButton(onClick = {
                        vm.change("rollback",obj("target" to row.getLong("revision")))
                        history = null
                    }) { Text("版本 " + row.getLong("revision") + " · " + row.str("action")) }
                }
            }
        },confirmButton = { TextButton(onClick = { history = null }) { Text("关闭") } })
    }
    memory?.let { m ->
        ObjectEditor("纠正记忆",m.child("value"),{ memory = null },{ value ->
            require(value.str("text").isNotBlank() && value.str("kind").isNotBlank()) { "请填写内容和类型" }
            vm.change("memory",m.put("value",value))
        }) { FactFields(it) }
    }
    fact?.let { item ->
        var name by remember(item) { mutableStateOf(item.str("key")) }
        ObjectEditor("修正当前事实",item.child("value"),{ fact = null },{ value ->
            require(name.isNotBlank() && value.str("text").isNotBlank() && value.str("kind").isNotBlank()) {
                "请填写名称、内容和类型"
            }
            val turn = save.rows("turns").last { !it.optBoolean("hidden") }
            val delta = turn.optJSONObject("correction")?.cloneJson()
                ?: obj("facts" to JSONObject(),"memories" to JSONArray())
            delta.getJSONObject("facts").put(name,value)
            vm.change("correct",obj("turn" to turn.str("id"),"value" to delta))
        }) {
            if (item.str("key").isEmpty()) Field("事实名称",name) { next -> name = next }
            else Text(name,style = MaterialTheme.typography.titleMedium)
            FactFields(it)
        }
    }
    correction?.let { t ->
        val initial = t.optJSONObject("correction") ?: obj("facts" to JSONObject(),"memories" to JSONArray())
        EditTextDialog("修正事实 · 按字段覆盖",initial.toString(2),{ correction = null }) {
            vm.change("correct",obj("turn" to t.str("id"),"value" to JSONObject(it)))
        }
    }
}

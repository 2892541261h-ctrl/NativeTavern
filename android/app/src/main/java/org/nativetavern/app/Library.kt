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
import android.graphics.BitmapFactory
import android.util.Base64
import android.widget.EditText
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties

@Composable
internal fun EditTextDialog(title: String, initial: String, dismiss: () -> Unit, save: (String) -> Unit) {
    var value by remember { mutableStateOf(initial) }
    val large = initial.length >= LARGE_DOCUMENT_CHARS
    var document by remember(initial) { mutableStateOf<EditText?>(null) }
    var error by remember { mutableStateOf("") }
    Dialog(onDismissRequest = dismiss,properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize().systemBarsPadding().imePadding()) {
            Column(Modifier.padding(18.dp),verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(title,style = MaterialTheme.typography.titleLarge)
                val field = Modifier.weight(1f).fillMaxWidth()
                if (large) {
                    DocumentEditor(initial,field) { document = it }
                } else {
                    OutlinedTextField(value,{ value = it },field)
                }
                if (error.isNotEmpty()) Text(error,color = MaterialTheme.colorScheme.error)
                Tools {
                    Action("取消",onClick = dismiss)
                    Button(enabled = !large || document != null,onClick = {
                        try { save(document?.text?.toString() ?: value); dismiss() }
                        catch (e: Exception) { error = e.message ?: "格式错误" }
                    }) { Text("保存") }
                }
            }
        }
    }
}
@Composable
internal fun Picker(label: String, choices: List<Pair<String,String>>, current: String, select: (String) -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        OutlinedButton(onClick = { expanded = true }) {
            Text(label + " · " + (choices.find { it.first == current }?.second ?: "未选择") + " ▾")
        }
        DropdownMenu(expanded,onDismissRequest = { expanded = false }) {
            choices.forEach { (key,name) ->
                DropdownMenuItem(text = { Text(name,maxLines = 3) },onClick = { select(key); expanded = false })
            }
        }
    }
}
@Composable
internal fun LibraryPicker(vm: TavernModel,kind: String,label: String,current: String,select: (String) -> Unit) {
    val options = listOf("" to if (kind == "connection") "本地演示" else "无") +
        vm.entries(kind).map { it.str("id") to it.title() }
    Picker(label,options,current,select)
}
@Composable
internal fun Options(vm: TavernModel, card: JSONObject?, dismiss: () -> Unit) {
    val initial = if (card == null) vm.save else JSONObject()
    var name by remember { mutableStateOf(card?.title() ?: vm.save.str("name")) }
    var persona by remember { mutableStateOf(initial.str("persona")) }
    var preset by remember { mutableStateOf(initial.str("preset")) }
    var book by remember { mutableStateOf(initial.str("book")) }
    var compat by remember { mutableStateOf(initial.child("compat").cloneJson().apply { if (card != null) put("embedded", true) }) }
    var greeting by remember { mutableStateOf("0") }
    AlertDialog(onDismissRequest = dismiss,title = { Text(if (card == null) "存档设置" else "开启新故事") },text = {
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Field("存档名",name) { name = it }
            LibraryPicker(vm,"persona","人设",persona) { persona = it }
            LibraryPicker(vm,"preset","预设",preset) { preset = it }
            LibraryPicker(vm,"book","附加世界书",book) { book = it }
            Text("扩展 · 仅在此存档启用")
            for ((key,label) in listOf("regex" to "独立正则","macro" to "宏","quick" to "快速回复","script" to "前端脚本")) {
                LibraryPicker(vm,key,label,compat.str(key)) { compat = compat.cloneJson().put(key,it) }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("启用角色卡内嵌正则",Modifier.weight(1f))
                Switch(compat.optBoolean("embedded"), { compat = compat.cloneJson().put("embedded",it) })
            }
            if (card != null) {
                val data = card.child("body").data()
                val other = data.optJSONArray("alternate_greetings") ?: JSONArray()
                val greetings = (listOf(data.str("first_mes")) + List(other.length()) { other.optString(it) })
                    .filter { it.isNotBlank() }.mapIndexed { i,x -> i.toString() to x.take(50) }
                if (greetings.isNotEmpty()) Picker("开场白",greetings,greeting) { greeting = it }
            }
        }
    },confirmButton = {
        Button(enabled = name.isNotBlank(),onClick = {
            val args = obj("name" to name,"persona" to persona,"preset" to preset,"book" to book,"compat" to compat)
            if (card != null) vm.create(args.put("card",card.str("id")).put("greeting",greeting.toInt()))
            else vm.change("configure",args)
            dismiss()
        }) { Text("确认") }
    },dismissButton = { TextButton(onClick = dismiss) { Text("取消") } })
}
@Composable
internal fun ImportButton(vm: TavernModel, kind: String) {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) vm.read(uri,kind)
    }
    Action("导入",!vm.busy) { launcher.launch(arrayOf("*/*")) }
}
@Composable
internal fun Collection(vm: TavernModel, kind: String, label: String, example: JSONObject) {
    var edit by remember { mutableStateOf<JSONObject?>(null) }
    Section(label) {
        Tools {
            ImportButton(vm,kind)
            Action("新建") { edit = obj("body" to example) }
        }
        vm.entries(kind).forEach { item ->
            Tools {
                TextButton(onClick = { edit = item }) { Text(item.title() + " · 编辑") }
                ExportControls(vm,item)
            }
        }
    }
    edit?.let { LibraryEditor(vm,kind,it) { edit = null } }
}
@Composable
internal fun Connection(vm: TavernModel, item: JSONObject, dismiss: () -> Unit) {
    val body = item.child("body")
    var name by remember { mutableStateOf(body.str("name")) }
    var url by remember { mutableStateOf(body.str("url").ifBlank { "https://api.openai.com/v1" }) }
    var model by remember { mutableStateOf(body.str("model")) }
    var key by remember { mutableStateOf("") }
    AlertDialog(onDismissRequest = dismiss,title = { Text("OpenAI 兼容连接") },text = {
        Column(Modifier.verticalScroll(rememberScrollState()),verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Field("连接名称",name) { name = it }
            Field("HTTPS 基础地址",url) { url = it }
            Field("模型名称",model) { model = it }
            OutlinedTextField(key,{ key = it },singleLine = true,visualTransformation = PasswordVisualTransformation(),
                label = { Text("API 密钥") })
            Hint("密钥仅保存在本机。留空将清除此连接的密钥。")
        }
    },confirmButton = {
        Button(onClick = {
            vm.put("connection",obj("name" to name,"url" to url.trim(),"model" to model),item.str("id"),key.trim())
            dismiss()
        }) { Text("保存") }
    },dismissButton = { TextButton(onClick = dismiss) { Text("取消") } })
}
@Composable
internal fun RestoreDialog(vm: TavernModel, summary: JSONObject) {
    val saves = summary.getInt("saves")
    AlertDialog(onDismissRequest = vm::cancelRestore, title = { Text("备份校验通过") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()),verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("备份内容",style = MaterialTheme.typography.titleSmall)
                Text("${summary.getInt("library")} 项资料 · ${summary.getInt("originals")} 份原件")
                Text("$saves 个存档 · ${summary.getInt("messages")} 条消息 · ${summary.getInt("events")} 个版本")
                if (saves == 0) Text("这份备份不含存档。恢复后本机存档将全部清空。",color = MaterialTheme.colorScheme.error)
                if (summary.optBoolean("legacy")) Hint("旧版备份没有变量日志，将从已保存的变量建立记录。")
                HorizontalDivider()
                Text("将替换本机 ${vm.library.rows("library").size} 项资料和 ${vm.library.rows("saves").size} 个存档，并清除模型密钥和脚本授权。恢复后需重新开启语义检索。")
                Hint("只恢复可信来源的文件。需要保留当前数据时，请取消并先导出备份。")
            }
        },
        confirmButton = {
            Button(onClick = vm::acceptRestore,enabled = !vm.busy) { Text("确认替换") }
        },
        dismissButton = { TextButton(onClick = vm::cancelRestore) { Text("取消") } })
}

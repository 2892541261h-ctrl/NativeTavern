package org.nativetavern.app

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import org.json.JSONObject

@Composable
internal fun SettingsScreen(vm: TavernModel) {
    val section = vm.navigation.settingsSection
    val settings = vm.settings
    val context = LocalContext.current
    val version = remember { context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty() }
    var connection by remember { mutableStateOf<JSONObject?>(null) }
    fun update(key: String, value: Any) = vm.put("settings", settings.cloneJson().put(key, value))
    val write = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { if (it != null) vm.export(it) }
    val read = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { if (it != null) vm.read(it, "restore") }
    val oldDb = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { if (it != null) vm.exportMigrationBackup(it) }
    BackHandler(section.isNotBlank()) { vm.navigation.settingsSection = "" }
    Column {
        DestinationHeader(when (section) { "connections" -> "模型连接"; "memory" -> "语义记忆检索"; "theme" -> "主题与配色"; "reading" -> "阅读偏好"; "data" -> "数据与恢复"; else -> "设置" },
            if (section.isBlank()) "让使用习惯，留在手边" else "设置",
            if (section.isBlank()) null else ({ vm.navigation.settingsSection = "" }))
        Page {
            when (section) {
                "" -> {
                    SettingsGroup("连接与模型")
                    ContentRow("模型连接", "聊天、世界推演与向量服务", "${vm.entries("connection").size} 个连接") { vm.navigation.settingsSection = "connections" }
                    ContentRow("语义记忆检索", "使用角色可见的记忆辅助检索", if (settings.optBoolean("semantic_memory")) "已开启" else "已关闭") { vm.navigation.settingsSection = "memory" }
                    SettingsGroup("外观与阅读")
                    ContentRow("主题与配色", "森林绿 · 明暗与系统动态配色", settings.str("theme").ifBlank { "跟随系统" }) { vm.navigation.settingsSection = "theme" }
                    ContentRow("阅读偏好", "正文字号、字体与背景", "${settings.optInt("font", 16)} sp") { vm.navigation.settingsSection = "reading" }
                    SettingsGroup("数据与恢复")
                    ContentRow("导出备份", "将当前资料与故事保存到文件") { write.launch("NativeTavern.json") }
                    ContentRow("恢复备份", "先检查文件内容，再确认替换") { read.launch(arrayOf("*/*")) }
                    ContentRow("升级前副本与权限", "导出可用的数据库副本，管理本次授权") { vm.navigation.settingsSection = "data" }
                    SettingsGroup("关于")
                    Hint("NativeTavern $version\n本地优先 · 原生阅读与角色故事")
                }
                "connections" -> {
                    Hint("聊天发送角色和可见上下文，世界推演还会发送幕后事实和脚本变量。两个服务独立选择，未配置时使用本地演示。")
                    LibraryPicker(vm, "connection", "聊天", settings.str("chat")) { update("chat", it) }
                    LibraryPicker(vm, "connection", "推演", settings.str("simulation")) { update("simulation", it) }
                    vm.entries("connection").forEach { item -> ContentRow(item.title(), item.child("body").str("model"), "HTTPS 兼容连接") { connection = item } }
                    Button(onClick = { connection = JSONObject() }) { Text("添加连接") }
                }
                "memory" -> {
                    Hint("默认关闭。启用后会把最近四条角色可见消息，以及首次索引或内容变化的角色可见记忆发送到所选 HTTPS 向量服务。幕后事实不会上传。服务不可用时回退到本地全文检索。")
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text("启用语义检索", Modifier.weight(1f))
                        Switch(settings.optBoolean("semantic_memory"), { enabled ->
                            if (enabled && vm.entries("connection").none { it.str("id") == settings.str("embedding") }) vm.notice = "请先选择有效的向量服务连接"
                            else update("semantic_memory", enabled)
                        })
                    }
                    LibraryPicker(vm, "connection", "向量服务", settings.str("embedding")) { update("embedding", it) }
                }
                "theme" -> {
                    Picker("主题", listOf("跟随系统", "浅色", "深色").map { it to it }, settings.str("theme").ifBlank { "跟随系统" }) { update("theme", it) }
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text("使用系统动态配色", Modifier.weight(1f))
                        Switch(settings.optBoolean("dynamic", false), { update("dynamic", it) })
                    }
                    Hint("关闭动态配色时使用森林绿与纸面主题。")
                }
                "reading" -> {
                    Picker("字号", (12..28 step 2).map { "$it" to "$it sp" }, settings.optInt("font", 16).toString()) { update("font", it.toInt()) }
                    Picker("正文字体", listOf("衬线", "系统").map { it to it }, settings.str("reading_font").ifBlank { "衬线" }) { update("reading_font", it) }
                    Picker("聊天背景", listOf("默认", "薄荷", "纸张").map { it to it }, settings.str("background").ifBlank { "默认" }) { update("background", it) }
                    HorizontalDivider()
                    Text("阅读预览", style = MaterialTheme.typography.titleMedium)
                    Text("晚风穿过林间，书页在灯下轻轻翻动。\n故事的下一刻，正等着你续写。", style = LocalReadingStyle.current)
                }
                "data" -> {
                    Hint("备份是明文 JSON，包含角色、对话、幕后信息和设置。密钥和脚本授权不会导出。请妥善保管。")
                    Tools {
                        Action("导出备份", !vm.busy) { write.launch("NativeTavern.json") }
                        Action("恢复备份", !vm.busy) { read.launch(arrayOf("*/*")) }
                    }
                    Hint("选择恢复文件后先校验并预览，确认后才替换本机数据。")
                    if (remember(vm.library) { vm.migrationBackup() } != null) {
                        Action("导出升级前数据库", !vm.busy) { oldDb.launch("NativeTavern-before.sqlite") }
                        Hint("SQLite 副本用于离线恢复，不能通过 JSON 恢复入口打开。")
                    } else Hint("当前没有升级前数据库副本。")
                    Action("撤销全部脚本权限", vm.grants.isNotEmpty()) { vm.grants = emptySet() }
                }
            }
        }
    }
    connection?.let { Connection(vm, it) { connection = null } }
}

@Composable
private fun SettingsGroup(title: String) {
    Text(title, Modifier.padding(top = 6.dp), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
}

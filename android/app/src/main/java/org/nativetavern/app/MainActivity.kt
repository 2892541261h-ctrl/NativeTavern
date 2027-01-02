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
import androidx.compose.ui.res.vectorResource
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray
import org.json.JSONObject
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.automirrored.outlined.Send
import androidx.compose.material.icons.outlined.*
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.lifecycle.viewmodel.compose.viewModel
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent { TavernApp(viewModel()) }
    }
}

@Composable
private fun TavernApp(vm: TavernModel) {
    val dark = when(vm.settings.str("theme")) {
        "深色" -> true
        "浅色" -> false
        else -> isSystemInDarkTheme()
    }
    val context = LocalContext.current
    val scheme = when {
        Build.VERSION.SDK_INT >= 31 && vm.settings.optBoolean("dynamic",true) ->
            if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        dark -> darkColorScheme(primary = Color(0xFF93D4C3), secondary = Color(0xFFEBC589),
            surface = Color(0xFF141D1B), background = Color(0xFF101816))
        else -> lightColorScheme(primary = Color(0xFF166357), secondary = Color(0xFF825524),
            primaryContainer = Color(0xFFCBEFE1), secondaryContainer = Color(0xFFFFE7C1),
            background = Color(0xFFFAF9F4), surface = Color(0xFFFAF9F4))
    }
    MaterialTheme(colorScheme = scheme) {
        vm.restoreSummary?.let { RestoreDialog(vm,it) }
        vm.inspection?.let { info ->
            AlertDialog(onDismissRequest = { vm.cancelImport() },title = { Text("导入兼容性报告") },text = {
                Column(Modifier.verticalScroll(rememberScrollState()),verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(info.str("name")+" · "+info.str("format").uppercase())
                    val notes = info.getJSONArray("report")
                    repeat(notes.length()) { Text("• "+notes.optString(it)) }
                    Hint("静态检查不能验证所有插件。原文件随备份保留，脚本不会自动运行。")
                }
            },confirmButton = { Button(onClick = { vm.acceptImport() },enabled = !vm.busy) { Text("确认导入") } },
                dismissButton = { TextButton(onClick = { vm.cancelImport() }) { Text("取消") } })
        }
        val labels = listOf(R.string.chats,R.string.cards,R.string.studio,R.string.settings)
        val icons = listOf(ImageVector.vectorResource(R.drawable.ic_forum),ImageVector.vectorResource(R.drawable.ic_badge),ImageVector.vectorResource(R.drawable.ic_tune),Icons.Outlined.Settings)
        val snack = remember { SnackbarHostState() }
        LaunchedEffect(vm.notice) {
            val msg = vm.notice
            if (msg.isNotBlank()) { snack.showSnackbar(msg); if (vm.notice == msg) vm.notice = "" }
        }
        BackHandler(enabled = vm.chat || vm.page != 0) {
            if (vm.page == 2 && vm.save.has("id")) vm.chat = true else vm.chat = false
            vm.page = 0
        }
        Scaffold(snackbarHost = { SnackbarHost(snack) },bottomBar = {
            if (!vm.chat) NavigationBar {
                labels.forEachIndexed { index, label ->
                    NavigationBarItem(selected = vm.page == index, onClick = { vm.page = index },
                        icon = { Icon(icons[index],null) }, label = { Text(stringResource(label)) })
                }
            }
        }) { padding ->
            Column(Modifier.padding(padding).fillMaxSize().imePadding()) {
                if (vm.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                if (!vm.chat && vm.phase.isNotBlank())
                    Text(vm.phase,Modifier.padding(horizontal = 16.dp, vertical = 4.dp),style = MaterialTheme.typography.bodySmall)
                if (vm.chat) Conversation(vm) else {
                    Row(Modifier.padding(horizontal = 20.dp,vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(stringResource(labels[vm.page]),style = MaterialTheme.typography.headlineMedium,
                            fontWeight = FontWeight.Bold,modifier = Modifier.weight(1f))
                        Text("NativeTavern",style = MaterialTheme.typography.labelLarge,color = scheme.primary)
                    }
                    when (vm.page) {
                        0 -> Saves(vm)
                        1 -> Cards(vm)
                        2 -> Studio(vm)
                        else -> Settings(vm)
                    }
                }
            }
        }
    }
}

@Composable
internal fun Section(title: String, detail: String = "", content: @Composable ColumnScope.() -> Unit) {
    Card(Modifier.fillMaxWidth(),shape = RoundedCornerShape(20.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
        Column(Modifier.padding(16.dp),verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(title,style = MaterialTheme.typography.titleMedium,fontWeight = FontWeight.Bold)
            if (detail.isNotBlank()) Hint(detail)
            content()
        }
    }
}

@Composable
internal fun Hint(text: String) {
    Text(text,style = MaterialTheme.typography.bodySmall,color = MaterialTheme.colorScheme.onSurfaceVariant)
}
@Composable
internal fun Tools(content: @Composable RowScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(8.dp),verticalAlignment = Alignment.CenterVertically,content = content)
}
@Composable
internal fun Action(label: String, enabled: Boolean = true, onClick: () -> Unit) {
    OutlinedButton(onClick = onClick,enabled = enabled) { Text(label) }
}
@Composable
internal fun Page(content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),content = content)
}
@Composable
internal fun Field(label: String, value: String, change: (String) -> Unit) {
    OutlinedTextField(value,change,Modifier.fillMaxWidth(),label = { Text(label) },maxLines = 8)
}
@Composable
internal fun Confirm(title: String, text: String, dismiss: () -> Unit, accept: () -> Unit) {
    AlertDialog(onDismissRequest = dismiss,title = { Text(title) },text = { Text(text) },
        confirmButton = { Button(onClick = { dismiss(); accept() }) { Text("确认") } },
        dismissButton = { TextButton(onClick = dismiss) { Text("取消") } })
}

@Composable
private fun Saves(vm: TavernModel) {
    var query by remember { mutableStateOf("") }
    var favorites by remember { mutableStateOf(false) }
    val results by produceState(JSONObject(),query,vm.library) {
        value = JSONObject()
        try { value = vm.search(query) }
        catch (e: kotlinx.coroutines.CancellationException) { throw e }
        catch (e: Exception) { vm.notice = e.message ?: "搜索失败" }
    }
    val saves = vm.library.rows("saves").filter {
        (!favorites || it.optBoolean("favorite")) && (it.str("name").contains(query,true) || results.has(it.str("id")))
    }.sortedByDescending { it.optBoolean("favorite") }
    LazyColumn(Modifier.fillMaxSize(),contentPadding = PaddingValues(16.dp),verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            Field("搜索存档和历史对话",query) { query = it }
            Tools {
                FilterChip(favorites,{ favorites = !favorites },label = { Text("仅收藏") })
                Button(onClick = { vm.page = 1 }) { Text("新建存档") }
            }
        }
        if (saves.isEmpty() && (query.isNotBlank() || favorites)) item {
            Hint("没有符合条件的存档")
        } else if (saves.isEmpty()) item {
            Section("从一张角色卡开始","新安装不会导入示例角色或聊天记录。导入自己的角色卡，或先创建空白角色。") {
                Button(onClick = { vm.page = 1 }) { Text("导入或创建角色") }
            }
        }
        items(saves,key = { it.str("id") }) { save ->
            Card(onClick = { vm.open(save.str("id"),results.child(save.str("id")).str("turn")) },modifier = Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp),verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text((if (save.optBoolean("favorite")) "★ " else "") + save.str("name"),
                        style = MaterialTheme.typography.titleMedium,fontWeight = FontWeight.SemiBold)
                    Text(results.child(save.str("id")).str("snippet").ifBlank { save.str("last").ifBlank { "尚未开始" } },maxLines = 2)
                    Hint(vm.entry(save.str("card")).title() + " · " + save.optInt("count") + " 条消息" +
                        if (save.optBoolean("pending")) " · 待推演" else "")
                }
            }
        }
    }
}

@Composable
private fun Conversation(vm: TavernModel) {
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val focusManager = LocalFocusManager.current
    val scope = rememberCoroutineScope()
    val save = vm.save
    val turns = remember(save) { save.rows("turns") }
    val list = rememberLazyListState()
    var query by remember { mutableStateOf("") }
    var search by remember { mutableStateOf(false) }
    var starred by remember { mutableStateOf(false) }
    var chosen by remember(save) { mutableStateOf(setOf<String>()) }
    var editing by remember { mutableStateOf<JSONObject?>(null) }
    var deleting by remember { mutableStateOf<JSONObject?>(null) }
    val display = vm.session.getJSONArray("display")
    val shown = remember(save,display,query,starred) {
        turns.withIndex().filter { (index,t) ->
            (!starred || t.optBoolean("bookmark")) && display.getString(index).contains(query,true)
        }
    }
    var panel by remember(save.str("id")) { mutableStateOf(false) }
    var match by remember(save.str("id")) { mutableStateOf(vm.focusTurn) }
    LaunchedEffect(turns.size,vm.stream.length,save.str("id")) {
        val index = if (vm.focusTurn.isEmpty()) -1 else shown.indexOfFirst { it.value.str("id") == vm.focusTurn }
        if (index >= 0) {
            list.scrollToItem(index)
            vm.focusTurn = ""
        } else if (query.isBlank() && !starred && shown.isNotEmpty()) {
            list.scrollToItem(shown.lastIndex + if (vm.stream.isEmpty()) 0 else 1)
        }
    }
    BackHandler(drawer.isOpen || search || chosen.isNotEmpty() || panel) {
        when {
            drawer.isOpen -> scope.launch { drawer.close() }
            panel -> panel = false
            chosen.isNotEmpty() -> chosen = emptySet()
            else -> { search = false; query = ""; starred = false }
        }
    }
    ModalNavigationDrawer(drawerState = drawer,drawerContent = {
        ModalDrawerSheet {
            Page {
                Text(stringResource(R.string.world),style = MaterialTheme.typography.headlineSmall)
                val player = vm.session.child("player")
                if (player.length() == 0) Hint("暂时没有已知的世界事实")
                player.keys().forEach { key ->
                    val fact = player.getJSONArray(key).getJSONObject(1)
                    Section(key,fact.str("time")) { Text(fact.str("text")) }
                }
                Action("关闭") { scope.launch { drawer.close() } }
            }
        }
    }) {
        Column(Modifier.fillMaxSize()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { vm.chat = false }) { Icon(Icons.AutoMirrored.Outlined.ArrowBack,stringResource(R.string.back)) }
                Column(Modifier.weight(1f)) {
                    Text(save.str("name"),maxLines = 1,fontWeight = FontWeight.Bold)
                    Hint(vm.phase.ifBlank { vm.entry(vm.settings.str("chat")).title().ifBlank { "本地演示" } })
                }
                IconButton(onClick = { vm.change("favorite") }) {
                    Icon(if (save.optBoolean("favorite")) Icons.Outlined.Star else ImageVector.vectorResource(R.drawable.ic_star_border),"收藏")
                }
                IconButton(onClick = { search = !search; if (!search) { query = ""; starred = false } }) { Icon(Icons.Outlined.Search,"搜索") }
                IconButton(onClick = { focusManager.clearFocus(); scope.launch { drawer.open() } }) { Icon(ImageVector.vectorResource(R.drawable.ic_map),stringResource(R.string.world)) }
                IconButton(onClick = { vm.chat = false; vm.page = 2 }) { Icon(ImageVector.vectorResource(R.drawable.ic_tune),"工作台") }
            }
            if (search) {
                Field("搜索全部对话",query) { query = it }
                FilterChip(starred,{ starred = !starred },label = { Text("只看书签") })
            }
            if (chosen.isNotEmpty()) Tools {
                val extra = obj("turn" to chosen.first(),"batch" to JSONArray(chosen.toList()))
                Text("已选 " + chosen.size)
                Action("切换隐藏") { vm.change("hide",extra) }
                Action("切换书签") { vm.change("bookmark",extra) }
                Action("删除") { deleting = extra }
                Action("取消") { chosen = emptySet() }
            }
            val bg = when(vm.settings.str("background")) {
                "纸张" -> MaterialTheme.colorScheme.secondaryContainer.copy(alpha = 0.32f)
                "薄荷" -> MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.38f)
                else -> MaterialTheme.colorScheme.background
            }
            LazyColumn(Modifier.weight(1f).fillMaxWidth().background(bg),state = list,
                contentPadding = PaddingValues(14.dp),verticalArrangement = Arrangement.spacedBy(12.dp)) {
                items(shown,key = { it.value.str("id") }) { (index,t) ->
                    val id = t.str("id")
                    val user = t.str("role") == "user"
                    val options = t.getJSONArray("choices")
                    val extra = obj("turn" to id)
                    var expanded by remember { mutableStateOf(false) }
                    Column(Modifier.fillMaxWidth(),horizontalAlignment = if (user) Alignment.End else Alignment.Start) {
                        Hint((if (user) vm.entry(save.str("persona")).title().ifBlank { "我" } else vm.card.str("name")) +
                            (if (t.optBoolean("bookmark")) "  ★" else "") + (if (id in chosen) "  ✓" else "") +
                            (if (id == match) " · 搜索结果" else ""))
                        Surface(onClick = { expanded = !expanded; match = "" },modifier = Modifier.fillMaxWidth(0.9f),
                            shape = RoundedCornerShape(16.dp), color = if (user) MaterialTheme.colorScheme.primaryContainer
                                else MaterialTheme.colorScheme.surfaceContainerHigh) {
                            val label = if (t.optBoolean("hidden") && !expanded) "已隐藏 · 点击查看"
                                else display.getString(index)
                            val html = if (user || expanded || t.optBoolean("hidden")) "" else messageHtml(label)
                            val size = vm.settings.optInt("font",16)
                            Text(if (html.isBlank()) label else messagePreview(label),Modifier.padding(14.dp),fontSize = size.sp,lineHeight = (size+9).sp)
                        }
                        if (!user && !t.optBoolean("hidden")) {
                            val html = messageHtml(display.getString(index))
                            if (html.isNotBlank()) InlinePanel(vm,html,id)
                        }
                        if (options.length() > 1) Tools {
                            val n = t.getInt("selected")
                            Action("上一条",n>0) { vm.change("select",extra.put("index",n-1)) }
                            Text((n+1).toString() + " / " + options.length())
                            Action("下一条",n+1<options.length()) { vm.change("select",extra.put("index",n+1)) }
                        }
                        if (expanded) Tools {
                            Action("分支") { vm.change("branch",extra) }
                            Action("编辑") { editing = t }
                            Action("书签") { vm.change("bookmark",extra) }
                            Action(if (t.optBoolean("hidden")) "显示" else "隐藏") { vm.change("hide",extra) }
                            Action("多选") { chosen = if (id in chosen) chosen - id else chosen + id }
                            Action("删除") { deleting = extra }
                        }
                    }
                }
                if (vm.stream.isNotEmpty()) item { Text(vm.stream,Modifier.padding(12.dp)) }
            }
            if (vm.queued.isNotEmpty()) Tools {
                Hint("已排队 · " + vm.queued.take(36))
                Action("取消排队") {
                    vm.draft = listOf(vm.queued,vm.draft).filter { it.isNotBlank() }.joinToString("\n")
                    vm.queued = ""
                }
            }
            Tools {
                if (vm.pending) {
                    if (!vm.busy) Action("重试推演") { vm.retry() }
                    Action("跳过推演") { vm.skip() }
                } else if (turns.lastOrNull()?.str("role") == "assistant" && !vm.busy) {
                    Action("重新生成") { vm.send("regenerate") }
                    Action("续写") { vm.send("continue") }
                }
                if (vm.phase.isNotBlank()) Action(stringResource(R.string.stop)) { vm.stop() }
                if (vm.draft.startsWith("/")) Action("执行命令",!vm.busy) { vm.command(vm.draft) }
                QuickButtons(vm)
                if (panelHtml(vm).isNotBlank()) {
                    Action(if (panel) "收起面板" else "互动面板") { panel = !panel }
                }
            }
            if (panel) {
                Column(Modifier.heightIn(max = 250.dp).verticalScroll(rememberScrollState())) {
                    ScriptPanel(vm)
                }
            }
            Row(Modifier.padding(8.dp),verticalAlignment = Alignment.CenterVertically,horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(vm.draft,{ vm.draft = it },Modifier.weight(1f),maxLines = 5,
                    placeholder = { Text("说点什么…") },shape = RoundedCornerShape(24.dp))
                FilledIconButton(onClick = { focusManager.clearFocus(); vm.send() },enabled = vm.draft.isNotBlank() && (!vm.busy || vm.phase == "推演中")) {
                    Icon(Icons.AutoMirrored.Outlined.Send,stringResource(R.string.send))
                }
            }
        }
    }
    editing?.let { t ->
        EditTextDialog("编辑消息",t.selected(),{ editing = null }) {
            vm.change("edit",obj("turn" to t.str("id"),"text" to it))
        }
    }
    deleting?.let { args ->
        Confirm("删除消息","之后的推演和脚本状态将失效。",{ deleting = null }) { vm.change("delete",args) }
    }
}

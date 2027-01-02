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
    NativeTavernTheme(vm.settings) {
        val navigation = vm.navigation
        val scheme = MaterialTheme.colorScheme
        val wide = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp >= 840
        val snack = remember { SnackbarHostState() }
        LaunchedEffect(vm.notice) {
            val message = vm.notice
            if (message.isNotBlank()) {
                snack.showSnackbar(message)
                if (vm.notice == message) vm.notice = ""
            }
        }
        vm.restoreSummary?.let { RestoreDialog(vm, it) }
        vm.inspection?.let { info ->
            AlertDialog(onDismissRequest = vm::cancelImport, title = { Text("导入兼容性报告") }, text = {
                Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text(info.str("name"), style = MaterialTheme.typography.titleMedium)
                    Hint(info.str("format").uppercase())
                    val notes = info.getJSONArray("report")
                    repeat(notes.length()) { Text(notes.optString(it), style = MaterialTheme.typography.bodyMedium) }
                    Hint("请核对识别结果。脚本运行需要另行授权，原文件随资料保留。")
                }
            }, confirmButton = { Button(onClick = vm::acceptImport, enabled = !vm.busy) { Text("确认导入") } },
                dismissButton = { TextButton(onClick = vm::cancelImport) { Text("取消") } })
        }
        BackHandler(enabled = navigation.canGoBack) { navigation.back() }
        Scaffold(containerColor = scheme.background, snackbarHost = { SnackbarHost(snack) }, bottomBar = {
            if (!wide && navigation.route == AppRoute.Home) {
                NavigationBar(containerColor = scheme.surface, tonalElevation = 0.dp) {
                    AppArea.entries.forEach { area ->
                        NavigationBarItem(selected = navigation.area == area,
                            onClick = { navigation.showArea(area) },
                            icon = { Icon(ImageVector.vectorResource(area.icon), null, Modifier.size(22.dp)) },
                            label = { Text(area.label, style = MaterialTheme.typography.labelMedium) },
                            colors = NavigationBarItemDefaults.colors(indicatorColor = scheme.primaryContainer))
                    }
                }
            }
        }) { padding ->
            Row(Modifier.padding(padding).fillMaxSize().imePadding()) {
                if (wide) NavigationRail(containerColor = scheme.surface) {
                    Spacer(Modifier.height(18.dp))
                    AppArea.entries.forEach { area ->
                        NavigationRailItem(selected = navigation.area == area,
                            onClick = { navigation.showArea(area) },
                            icon = { Icon(ImageVector.vectorResource(area.icon), null) },
                            label = { Text(area.label) })
                    }
                }
                Column(Modifier.weight(1f).fillMaxHeight()) {
                    if (vm.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                    when (val route = navigation.route) {
                        AppRoute.Home -> {
                            Column(Modifier.padding(start = 22.dp, end = 20.dp, top = 15.dp, bottom = 10.dp)) {
                                Text(navigation.area.label, style = MaterialTheme.typography.headlineMedium)
                                Text(when (navigation.area) {
                                    AppArea.Characters -> "每个故事，都从一次相遇开始"
                                    AppArea.Stories -> "那些还在继续的片刻"
                                    AppArea.Materials -> "故事会用到的底稿"
                                    AppArea.Extensions -> "脚本与快捷回复，各有所属"
                                    AppArea.Settings -> "让使用习惯，留在手边"
                                }, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
                            }
                            when (navigation.area) {
                                AppArea.Characters -> Cards(vm)
                                AppArea.Stories -> Saves(vm)
                                AppArea.Materials -> MaterialsHome(vm)
                                AppArea.Extensions -> ExtensionsHome(vm)
                                AppArea.Settings -> Settings(vm)
                            }
                        }
                        AppRoute.Conversation -> Conversation(vm)
                        AppRoute.Workbench -> Studio(vm)
                        is AppRoute.Character -> Cards(vm)
                        is AppRoute.Document -> LibraryEditor(vm, route.kind, route.item) { navigation.back() }
                    }
                }
            }
        }
    }
}

@Composable
private fun MaterialsHome(vm: TavernModel) {
    Page {
        Collection(vm, "persona", "玩家人设", obj("name" to "新人设", "description" to ""))
        Collection(vm, "book", "世界书", obj("name" to "新世界书", "entries" to JSONArray()))
        Collection(vm, "preset", "提示词预设", obj("name" to "新预设", "prompts" to JSONArray()))
        Collection(vm, "regex", "独立正则", obj("name" to "新正则", "findRegex" to "", "replaceString" to ""))
    }
}

@Composable
private fun ExtensionsHome(vm: TavernModel) {
    Page {
        Collection(vm, "script", "助手脚本", obj("name" to "新脚本", "content" to ""))
        Collection(vm, "quick", "快捷回复", obj("name" to "快捷回复", "qrList" to JSONArray()))
        Collection(vm, "macro", "自定义宏", obj("name" to "新宏", "macros" to JSONObject()))
        Section("授权管理", "授权按故事和面板内容区分，应用会话结束后失效。") {
            Hint(if (vm.grants.isEmpty()) "当前没有已授权的脚本" else "当前有 ${vm.grants.size} 项授权")
            Action("撤销全部脚本权限", vm.grants.isNotEmpty()) { vm.grants = emptySet() }
        }
    }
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
                Button(onClick = { vm.page = 0 }) { Text("新建存档") }
            }
        }
        if (saves.isEmpty() && (query.isNotBlank() || favorites)) item {
            Hint("没有符合条件的存档")
        } else if (saves.isEmpty()) item {
            Section("从一张角色卡开始","新安装不会导入示例角色或聊天记录。导入自己的角色卡，或先创建空白角色。") {
                Button(onClick = { vm.page = 0 }) { Text("导入或创建角色") }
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
                IconButton(onClick = { vm.navigation.push(AppRoute.Workbench) }) { Icon(ImageVector.vectorResource(R.drawable.ic_tune),"工作台") }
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

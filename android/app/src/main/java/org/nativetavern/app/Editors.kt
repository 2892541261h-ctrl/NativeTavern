package org.nativetavern.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import org.json.JSONArray
import org.json.JSONObject
import kotlinx.coroutines.launch

// A PNG's base64 image can be much larger than the editable JSON. Skip it
// before serializing the private draft and keep the original string intact.
internal fun JSONObject.editorFields(): JSONObject {
    if (!has("_avatar_png")) return this
    return JSONObject(this, keys().asSequence().filterNot { it == "_avatar_png" }.toList().toTypedArray())
}

internal fun JSONObject.withEditorAvatar(source: JSONObject) = apply {
    source.opt("_avatar_png")?.let { put("_avatar_png", it) }
}

/** All controls edit a private copy. Unrecognized fields never pass through a lossy DTO. */
@Composable
internal fun ObjectEditor(
    title: String,
    original: JSONObject,
    dismiss: () -> Unit,
    save: (JSONObject) -> Unit,
    validate: suspend (JSONObject) -> Unit = {},
    fields: @Composable (JSONObject) -> Unit
) {
    var draft by remember(original) {
        mutableStateOf(original.editorFields().cloneJson().withEditorAvatar(original))
    }
    var raw by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf("") }
    var problems by remember { mutableStateOf(setOf<String>()) }
    var saving by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    Dialog(onDismissRequest = dismiss,properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(Modifier.fillMaxSize().systemBarsPadding().imePadding()) {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(title,Modifier.weight(1f),style = MaterialTheme.typography.titleLarge)
                    TextButton(onClick = { raw = true }) { Text("高级 JSON") }
                }
                HorizontalDivider()
                CompositionLocalProvider(LocalValidation provides { id,invalid ->
                    problems = if (invalid) problems + id else problems - id
                }) {
                    Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(vertical = 14.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        key(draft) { fields(draft) }
                    }
                }
                if (error.isNotBlank()) Text(error,color = MaterialTheme.colorScheme.error)
                Tools {
                    Action("取消",onClick = dismiss)
                    Button(enabled = problems.isEmpty() && !saving,onClick = {
                        scope.launch {
                            saving = true
                            try { validate(draft); save(draft); dismiss() }
                            catch (e: kotlinx.coroutines.CancellationException) { throw e }
                            catch (e: Exception) { error = e.message ?: "格式错误" }
                            finally { saving = false }
                        }
                    }) { Text(if (saving) "正在校验" else "保存") }
                }
            }
        }
    }
    if (raw) {
        val initial = remember(draft) { draft.editorFields().toString(2) }
        EditTextDialog("高级 JSON · 应用后请保存",initial,{ raw = false }) { value ->
            draft = readJsonObject(value).withEditorAvatar(draft)
            problems = emptySet()
        }
    }
}

private val LocalValidation = staticCompositionLocalOf<(String,Boolean) -> Unit> { { _,_ -> } }

@Composable
private fun TextValue(body: JSONObject, key: String, title: String) {
    var text by remember(body,key) { mutableStateOf(body.str(key)) }
    Field(title,text) { text = it; body.put(key,it) }
}

@Composable
private fun ListValue(body: JSONObject, key: String, title: String, multi: Boolean = false) {
    var text by remember(body,key) {
        val a = body.optJSONArray(key) ?: JSONArray()
        mutableStateOf(List(a.length()) { a.optString(it) }.joinToString(if (multi) "\n" else "，"))
    }
    Field(title,text) { input ->
        text = input
        val values = if (multi) input.lines() else input.split('，',',')
        body.put(key,JSONArray(values.map { it.trim() }.filter { it.isNotEmpty() }))
    }
}

@Composable
private fun NumberValue(
    body: JSONObject, key: String, title: String, default: Number, min: Double = 0.0, max: Double = 131072.0
) {
    var text by remember(body,key) { mutableStateOf(body.str(key).ifBlank { default.toString() }) }
    val report = LocalValidation.current
    val id = remember(body,key) { System.identityHashCode(body).toString()+"."+key }
    var invalid by remember(body,key) { mutableStateOf(false) }
    DisposableEffect(id) { onDispose { report(id,false) } }
    OutlinedTextField(text,{ input ->
        text = input
        val value: Number? = if (default is Int) input.toIntOrNull() else input.toDoubleOrNull()
        invalid = value == null || value.toDouble() !in min..max
        report(id,invalid)
        if (!invalid) body.put(key,value)
    },Modifier.fillMaxWidth(),label = { Text(title) },singleLine = true,isError = invalid)
}

@Composable
private fun Flag(body: JSONObject, key: String, label: String, default: Boolean = false) {
    var checked by remember(body,key) { mutableStateOf(body.optBoolean(key,default)) }
    Row(Modifier.fillMaxWidth(),verticalAlignment = Alignment.CenterVertically) {
        Text(label,Modifier.weight(1f))
        Switch(checked,{ checked = it; body.put(key,it) })
    }
}

@Composable
private fun Choice(body: JSONObject, key: String, label: String, options: List<Pair<String,String>>) {
    var current by remember(body,key) { mutableStateOf(body.str(key).ifBlank { options.first().first }) }
    Picker(label,options,current) { current = it; body.put(key,it) }
}

@Composable
private fun ObjectList(
    body: JSONObject, field: String, label: String, new: () -> JSONObject,
    title: (JSONObject) -> String, fields: @Composable (JSONObject) -> Unit
) {
    val dictionary = body.optJSONObject(field)
    val rows = remember(body,field) {
        val result = mutableStateListOf<JSONObject>()
        if (dictionary == null) result.addAll(body.rows(field))
        else dictionary.keys().forEach { dictionary.optJSONObject(it)?.let { row -> result.add(row) } }
        result
    }
    var active by remember(body,field) { mutableStateOf<JSONObject?>(null) }
    fun sync() { if (dictionary == null) body.put(field,JSONArray(rows.toList())) }
    fun move(index: Int, offset: Int) {
        val entry = rows.removeAt(index)
        rows.add(index+offset,entry)
        sync()
    }
    Text(label+" · "+rows.size,style = MaterialTheme.typography.titleMedium)
    rows.forEachIndexed { i,row ->
        key(row) {
            OutlinedCard(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(horizontal = 12.dp,vertical = 6.dp),verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    TextButton(onClick = { active = if (active === row) null else row }) {
                        Text((i+1).toString()+" · "+title(row).take(40)+if (active === row) " ▴" else " ▾")
                    }
                    if (active === row) {
                        fields(row)
                        Tools {
                            if (dictionary == null) {
                                Action("上移",i>0) { move(i,-1) }
                                Action("下移",i<rows.lastIndex) { move(i,1) }
                            }
                            Action("移除") {
                                if (dictionary != null) {
                                    dictionary.keys().asSequence().firstOrNull { dictionary.opt(it) === row }
                                        ?.let { dictionary.remove(it) }
                                }
                                rows.removeAt(i)
                                active = null
                                sync()
                            }
                        }
                    }
                }
            }
        }
    }
    Action("添加"+label) {
        val item = new()
        if (field == "entries") {
            val id = (rows.maxOfOrNull { it.optInt("id",it.optInt("uid",0)) } ?: 0)+1
            item.put("id",id)
            if (dictionary != null) {
                var n = id
                while (dictionary.has(n.toString())) n++
                dictionary.put(n.toString(),item.put("id",n))
            }
        }
        rows.add(item)
        active = item
        sync()
    }
}

private val names = mapOf("rules" to "扮演规则","character" to "角色","persona" to "玩家人设",
    "lore" to "世界书","world" to "有效事实","memory" to "记忆","history" to "对话原文","post" to "末尾指令")

@Composable
private fun PresetFields(body: JSONObject) {
    Section("采样与预算","预算按字符计算。回复上限使用模型 token。") {
        NumberValue(body,"temperature","温度（0–2）",0.85,max = 2.0)
        NumberValue(body,"top_p","Top P（0–1）",1.0,max = 1.0)
        NumberValue(body,"frequency_penalty","频率惩罚",0.0,-2.0,2.0)
        NumberValue(body,"presence_penalty","存在惩罚",0.0,-2.0,2.0)
        NumberValue(body,"max_tokens","回复上限",body.optInt("openai_max_tokens",1024),1.0,32768.0)
        Choice(body,"tokenizer","计量方式",listOf("cl100k_base" to "cl100k_base","o200k_base" to "o200k_base","chars" to "字符估算"))
        NumberValue(body,"recursion_limit","世界书递归上限",8,1.0,32.0)
        NumberValue(body,"budget","上下文总预算",body.optInt("openai_max_context",8192),256.0)
        NumberValue(body,"lore_budget","世界书预算",2048)
        NumberValue(body,"memory_budget","记忆预算",2048)
    }
    if (body.has("modules")) {
        ObjectList(body,"modules","提示词模块",{ obj("key" to "custom","text" to "") },
            { names[it.str("key")] ?: it.str("key") }) { row ->
            Flag(row,"enabled","启用",true)
            if (row.str("key") != "history") {
                Choice(row,"role","身份",listOf("system" to "系统","user" to "用户","assistant" to "角色"))
                NumberValue(row,"depth","从末尾插入深度（0 按顺序）",0)
                if (row.str("key") != "lore") TextValue(row,"text","自定义模板，留空使用内置内容")
            }
        }
    } else Hint("导入的聊天补全预设保留原始顺序，可在高级 JSON 里调整 prompts 和 prompt_order。")
    ObjectList(body,"regex","正则规则",{ obj("stage" to "input","find" to "","replace" to "") },
        { it.str("find").ifBlank { "新规则" } }) { row ->
        Flag(row,"enabled","启用",true)
        Choice(row,"stage","执行阶段",listOf("input" to "用户输入","output" to "模型输出",
            "display" to "界面显示","context" to "上下文"))
        TextValue(row,"find","匹配模式")
        TextValue(row,"replace","替换为")
    }
}

@Composable
internal fun BookFields(body: JSONObject) {
    Flag(body,"recursive_scanning","递归触发",true)
    NumberValue(body,"scan_depth","回看消息数",4)
    ObjectList(body,"entries","世界书条目",{ obj("content" to "","keys" to JSONArray()) },
        { it.str("comment").ifBlank { it.str("content").ifBlank { "新条目" } } }) { row ->
        if (row.has("disable")) Flag(row,"disable","禁用") else Flag(row,"enabled","启用",true)
        TextValue(row,"comment","标题")
        TextValue(row,"content","注入内容")
        Flag(row,"constant","常驻")
        ListValue(row,if (row.has("key")) "key" else "keys","主关键词，逗号分隔")
        Flag(row,"selective","需要副关键词")
        ListValue(row,if (row.has("keysecondary")) "keysecondary" else "secondary_keys","副关键词，逗号分隔")
        Flag(row,"use_regex","按正则表达式匹配")
        NumberValue(row,"selectiveLogic","副关键词逻辑 · 0 任一 / 1 非全部 / 2 全不 / 3 全部",0,max = 3.0)
        Flag(row,"matchWholeWords","完整单词")
        Flag(row,"case_sensitive","区分大小写")
        Flag(row,"excludeRecursion","不被递归激活")
        Flag(row,"preventRecursion","不触发后续递归")
        Flag(row,"delayUntilRecursion","仅递归时激活")
        NumberValue(row,"position","插入点 · 0–1 角色前后 / 2–3 注释前后 / 4 深度 / 5–6 示例前后",0,max = 6.0)
        NumberValue(row,"priority","优先级",row.optInt("order",100))
        NumberValue(row,"depth","插入深度",0)
        NumberValue(row,"probability","命中概率（%）",100,max = 100.0)
        NumberValue(row,"sticky","持续轮数",0)
        NumberValue(row,"cooldown","冷却轮数",0)
        NumberValue(row,"delay","延迟轮数",0)
        TextValue(row,"group","互斥组")
    }
}

@Composable
internal fun LibraryEditor(vm: TavernModel,kind: String,item: JSONObject,dismiss: () -> Unit) {
    val title = when(kind) {
        "card" -> "角色卡"
        "preset" -> "提示词预设"
        "book" -> "世界书"
        "regex" -> "独立正则"
        "script" -> "助手脚本"
        "quick" -> "快捷回复"
        "macro" -> "自定义宏"
        else -> "玩家人设"
    }
    ObjectEditor(title,item.child("body"),dismiss,{ body ->
        require(body.data().str("name").isNotBlank() || kind in listOf("book","preset","regex","script","quick","macro")) { "请填写名称" }
        vm.put(kind,body,item.str("id"))
    }, validate = { if (kind == "regex") vm.validateRegex(it) }) { body ->
        val data = if (kind == "card") body.data() else body
        if (kind != "regex") TextValue(data,"name","名称")
        if (item.has("id")) Tools { ExportControls(vm,item) }
        when(kind) {
            "card" -> {
                ListValue(data,"tags","标签，逗号分隔")
                TextValue(data,"description","角色描述")
                TextValue(data,"personality","性格")
                TextValue(data,"scenario","场景")
                TextValue(data,"motivation","动机")
                TextValue(data,"goals","当前目标")
                TextValue(data,"relationships","关系")
                TextValue(data,"first_mes","开场白")
                ListValue(data,"alternate_greetings","其他开场白，每行一条",true)
                TextValue(data,"mes_example","示例对话")
                TextValue(data,"system_prompt","扮演约束")
                TextValue(data,"post_history_instructions","末尾指令")
                Action("内嵌正则", item.has("id")) { dismiss(); vm.navigation.push(AppRoute.EmbeddedRegex(item.str("id"))) }
                Action("内嵌世界书", item.has("id")) { dismiss(); vm.navigation.push(AppRoute.EmbeddedBook(item.str("id"))) }
            }
            "preset" -> PresetFields(body)
            "book" -> BookFields(body)
            "regex" -> if (body.has("items")) ObjectList(body,"items","规则",{ newDocument("regex") },
                { it.str("scriptName").ifBlank { it.str("name") } }) { RegexFields(it) } else RegexFields(body)
            "script" -> {
                Flag(body,"enabled","启用",true)
                TextValue(body,"content","脚本源码")
                Hint("运行前需要在故事面板中授权。外部模块与部分酒馆助手接口尚未适配。")
            }
            "quick" -> ObjectList(body,if (body.has("items")) "items" else "qrList","快捷回复",{ obj("label" to "新回复","message" to "") },
                { it.str("label") }) {
                TextValue(it,"label","按钮名称")
                TextValue(it,if (it.has("mes")) "mes" else "message","内容或命令")
                Flag(it,"isHidden","隐藏按钮")
            }
            "macro" -> TextValue(body,"description","备注（宏映射在高级 JSON 中编辑）")
            else -> TextValue(data,"description","经历、偏好与身份")
        }
    }
}

@Composable
internal fun RegexFields(body: JSONObject) {
    TextValue(body,if (body.has("name") && !body.has("scriptName")) "name" else "scriptName","规则名称")
    TextValue(body,if (body.has("find") && !body.has("findRegex")) "find" else "findRegex","匹配表达式")
    TextValue(body,if (body.has("replace") && !body.has("replaceString")) "replace" else "replaceString","替换内容")
    Flag(body,"disabled","禁用规则")
    if (body.has("enabled")) Flag(body,"enabled","启用",true)
    if (body.has("stage")) Choice(body,"stage","执行阶段",listOf("input" to "用户输入","output" to "角色输出","display" to "界面显示","context" to "提示词","lore" to "世界书"))
    else {
        val places = body.optJSONArray("placement") ?: JSONArray()
        val current = remember(body) { mutableStateListOf<Int>().apply { repeat(places.length()) { add(places.optInt(it)) } } }
        Hint("作用阶段；全部不选时沿用引擎的全部阶段")
        Tools {
            listOf(1 to "用户输入",2 to "角色输出",3 to "命令",5 to "世界书",6 to "推理").forEach { (id,label) ->
                FilterChip(id in current, { if (id in current) current.remove(id) else current.add(id); body.put("placement",JSONArray(current.toList())) }, label = { Text(label) })
            }
        }
    }
    Flag(body,"markdownOnly","仅影响显示")
    Flag(body,"promptOnly","仅影响提示词")
    NumberValue(body,"minDepth","最小深度（-1 为不限）",-1,-1.0)
    NumberValue(body,"maxDepth","最大深度（-1 为不限）",-1,-1.0)
    ListValue(body,"trimStrings","捕获结果裁剪，每行一项",true)
    Hint("保留未知字段。保存前校验 JavaScript 正则；不会自动运行 HTML 面板。")
}

@Composable
internal fun FactFields(fact: JSONObject) {
    TextValue(fact,"text","内容")
    TextValue(fact,"kind","类型")
    TextValue(fact,"time","剧情时间")
    ListValue(fact,"people","涉及人物，逗号分隔")
    ListValue(fact,"known","知情者，逗号分隔")
    Hint("公开用 *，玩家用 player，角色用名字。留空仅幕后可见。")
    NumberValue(fact,"importance","重要度（0–10）",0,max = 10.0)
    Flag(fact,"locked","锁定")
    Flag(fact,"disabled","禁用")
}

package org.nativetavern.app

import android.app.Application
import android.net.Uri
import android.util.Base64
import androidx.compose.runtime.*
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.*
import org.json.JSONArray
import org.json.JSONObject
import uniffi.native_tavern.Listener
import uniffi.native_tavern.Tavern
import java.io.ByteArrayOutputStream

internal fun obj(vararg pairs: Pair<String, Any?>) = JSONObject().apply {
    pairs.forEach { put(it.first, it.second) }
}
internal fun JSONObject.str(key: String): String = if (isNull(key)) "" else optString(key)
internal fun JSONObject.child(key: String) = optJSONObject(key) ?: JSONObject()
internal fun JSONObject.rows(key: String): List<JSONObject> {
    val items = optJSONArray(key) ?: return emptyList()
    return List(items.length()) { items.getJSONObject(it) }
}
internal fun JSONObject.data() = optJSONObject("data") ?: this
internal fun JSONObject.selected() = getJSONArray("choices").getString(getInt("selected"))
internal fun JSONObject.title() = child("body").data().str("name").ifBlank {
    child("body").str("scriptName").ifBlank {
        listOf(str("kind"),str("id").take(6)).filter(String::isNotBlank).joinToString(" · ")
    }
}
internal fun JSONObject.cloneJson() = readJsonObject(toString())
internal fun decode(raw: String): Any {
    val response = readJsonObject(raw)
    if (response.has("error")) error(response.getString("error"))
    return response.get("ok")
}

internal class TavernModel(private val app: Application) : AndroidViewModel(app) {
    private val core by lazy { Tavern(app.getDatabasePath("tavern.db").apply { parentFile?.mkdirs() }.path) }
    private val vault = Vault(app)
    var library by mutableStateOf(JSONObject())
    var session by mutableStateOf(JSONObject())
    var busy by mutableStateOf(false)
    var phase by mutableStateOf("")
    var stream by mutableStateOf("")
    var lastEvent by mutableStateOf("")
    var draft by mutableStateOf("")
    var queued by mutableStateOf("")
    var inspection by mutableStateOf<JSONObject?>(null)
    private var imported: JSONObject? = null
    // Keep exactly the file we checked, even if the document provider changes
    // or the activity is recreated while the confirmation dialog is open.
    private class PendingRestore(val json: String, val summary: JSONObject)
    private var pendingRestore by mutableStateOf<PendingRestore?>(null)
    val restoreSummary get() = pendingRestore?.summary
    var notice by mutableStateOf("")
    val navigation = TavernNavigation()
    var page: Int
        get() = navigation.area.ordinal
        set(value) { navigation.showArea(AppArea.entries.getOrElse(value) { AppArea.Characters }) }
    var chat: Boolean
        get() = navigation.route == AppRoute.Conversation
        set(value) {
            if (value) navigation.push(AppRoute.Conversation)
            else if (chat) navigation.back()
        }
    var focusTurn by mutableStateOf("")
    var debug by mutableStateOf("")
    var skipRequested by mutableStateOf(false)
    var grants by mutableStateOf(setOf<String>())
    val runtimeNotes = mutableStateListOf<String>()
    fun recordRuntime(message: String) {
        runtimeNotes.add(0, message)
        while (runtimeNotes.size > 30) runtimeNotes.removeAt(runtimeNotes.lastIndex)
    }
    val save get() = session.child("save")
    val pending get() = !session.isNull("pending")
    val settings get() = entry("settings").child("body")
    val card get() = entry(save.str("card")).child("body").data()
    fun entries(kind: String) = library.rows("library").filter { it.str("kind") == kind }
    fun entry(id: String) = library.rows("library").firstOrNull { it.str("id") == id } ?: JSONObject()
    private suspend fun call(a: JSONObject) = withContext(Dispatchers.IO) { decode(core.call(a.toString())) }
    suspend fun search(text: String): JSONObject {
        if (text.isBlank()) return JSONObject()
        delay(150)
        return call(obj("action" to "search","text" to text)) as JSONObject
    }
    suspend fun searchAll(text: String): JSONObject {
        if (text.isBlank()) return JSONObject()
        delay(150)
        return call(obj("action" to "search_all", "text" to text)) as JSONObject
    }
    fun editDocument(kind: String, item: JSONObject) { navigation.push(AppRoute.Document(kind, item)) }
    private suspend fun refresh() { library = call(obj("action" to "list")) as JSONObject }
    private fun request(action: String) = obj("action" to action, "id" to save.str("id"),
        "revision" to save.optLong("revision"))
    private fun task(block: suspend () -> Unit) {
        if (busy) { notice = "正在处理，请稍后再试"; return }
        busy = true
        viewModelScope.launch {
            try { block() }
            catch (e: CancellationException) { throw e }
            catch (e: Exception) { notice = e.message ?: "操作失败" }
            finally { busy = false; phase = ""; stream = ""; skipRequested = false }
        }
    }
    init {
        task { refresh() }
    }
    fun put(kind: String, body: JSONObject, id: String = "", secret: String? = null) = task {
        val result = call(obj("action" to "put","kind" to kind,"body" to body,"id" to id)) as JSONObject
        if (kind == "connection" && secret != null) withContext(Dispatchers.IO) { vault.write(result.str("id"), body.str("url"), secret) }
        if (kind == "card") revoke(id)
        refresh()
        if (id.isNotEmpty() && ((kind == "preset" && id == save.str("preset")) || (kind == "card" && id == save.str("card")))) {
            activate(call(request("open")) as JSONObject)
        }
        debug = ""
        notice = "已保存"
    }
    private fun activate(view: JSONObject) {
        if (save.str("id") != view.child("save").str("id")) {
            queued = ""; draft = ""; focusTurn = ""
            runtimeNotes.clear()
        }
        session = view
        val warning = listOf(view.str("ec_warning"),view.str("display_error"),view.str("retrieval_warning"))
            .filter { it.isNotBlank() }.joinToString("\n")
        if (warning.isNotBlank()) notice = warning
        lastEvent = ""
        debug = ""
    }
    fun open(id: String, focus: String = "") = task {
        activate(call(obj("action" to "open","id" to id)) as JSONObject)
        focusTurn = focus
        navigation.push(AppRoute.Conversation)
    }
    fun create(options: JSONObject) = task {
        activate(call(options.put("action","create")) as JSONObject)
        refresh(); navigation.push(AppRoute.Conversation)
    }
    fun change(action: String, extra: JSONObject = JSONObject()) = task {
        val req = request(action)
        extra.keys().forEach { req.put(it,extra.get(it)) }
        activate(call(req) as JSONObject)
        refresh()
        if (pending && action in listOf("select","edit","hide","delete","memory","correct")) simulateAll()
    }
    fun preview() = task {
        val args = request("preview").put("text",draft).put("connection",settings.str("chat"))
        debug = (call(args) as JSONObject).toString(2)
    }
    fun revisions(done: (JSONArray) -> Unit) = task { done(call(request("history")) as JSONArray) }
    fun variableHistory(done: (JSONArray) -> Unit) = task {
        val current = session
        val records = call(request("ec_history")) as JSONArray
        if (session === current) done(records)
    }
    private suspend fun generate(action: String, text: String = "") {
        val sim = action == "simulate"
        phase = if (sim) "推演中" else "生成中"
        stream = ""
        val id = settings.str(if (sim) "simulation" else "chat")
        val req = request(action).put("connection",id).put("text",text)
        val response = withContext(Dispatchers.IO) {
            val key = if (id.isBlank()) "" else vault.read(id,entry(id).child("body").str("url"))
            val embeddingId = settings.str("embedding")
            val embeddingKey = if (!sim && settings.optBoolean("semantic_memory") && embeddingId.isNotBlank()) {
                vault.read(embeddingId,entry(embeddingId).child("body").str("url"))
            } else ""
            decode(core.generate(req.toString(), key, embeddingKey, object : Listener {
                override fun token(piece: String) {
                    viewModelScope.launch(Dispatchers.Main) { if (phase == "生成中") stream += piece }
                }
            })) as JSONObject
        }
        activate(response)
        lastEvent = if (sim) "generation_ended" else "message_received"
        stream = ""
        refresh()
    }
    private suspend fun simulateAll() {
        while (pending) {
            try { generate("simulate") }
            catch (e: CancellationException) { throw e }
            catch (e: Exception) {
                if (!skipRequested) throw e
                activate(call(request("skip")) as JSONObject)
            }
            skipRequested = false
        }
        if (queued.isNotBlank()) {
            val text = queued
            queued = ""
            try { generate("send",text) }
            catch (e: Exception) {
                if (draft.isEmpty()) draft = text else queued = text
                throw e
            }
            simulateAll()
        }
    }
    fun send(action: String = "send") {
        if (action == "send" && draft.isBlank()) return
        if (action == "send" && (pending || phase == "推演中")) {
            if (queued.isNotBlank()) { notice = "已有一条排队消息"; return }
            queued = draft; draft = ""
            if (!busy) task { simulateAll() }
            return
        }
        task {
            val submitted = draft
            generate(action,submitted)
            if (action == "send" && draft == submitted) draft = ""
            simulateAll()
        }
    }
    fun retry() = task { simulateAll() }
    fun stop() { core.stop() }
    fun skip() {
        if (phase == "推演中") { skipRequested = true; stop(); return }
        task {
            activate(call(request("skip")) as JSONObject)
            refresh()
            simulateAll()
        }
    }
    fun revoke(id: String) { grants = grants.filterNot { it.startsWith("$id|") }.toSet() }
    suspend fun validateRegex(body: JSONObject) {
        call(obj("action" to "inspect", "kind" to "regex", "bytes" to Base64.encodeToString(body.toString().toByteArray(), Base64.NO_WRAP)))
    }
    fun grant(origin: String) { grants = grants + (save.str("card") + "|" + origin) }
    fun authorized(origin: String) = (save.str("card") + "|" + origin) in grants
    fun read(uri: Uri, kind: String) = task {
        if (kind == "restore") {
            cancelRestore()
            phase = "正在校验备份"
        }
        val bytes = withContext(Dispatchers.IO) {
            checkNotNull(app.contentResolver.openInputStream(uri)).use { input ->
                val buffer = ByteArrayOutputStream()
                val block = ByteArray(16384)
                while (true) {
                    val n = input.read(block)
                    if (n < 0) break
                    require(buffer.size() + n <= 64*1024*1024) { "文件超过 64 MiB" }
                    buffer.write(block,0,n)
                }
                buffer.toByteArray()
            }
        }
        if (kind == "restore") {
            val json = withContext(Dispatchers.Default) { bytes.decodeToString(throwOnInvalidSequence = true) }
            val summary = call(obj("action" to "inspect_backup","backup" to json)) as JSONObject
            pendingRestore = PendingRestore(json, summary)
        } else {
            inspectImport(kind,bytes)
        }
    }
    fun cancelRestore() { pendingRestore = null }
    fun acceptRestore() = task {
        val checked = pendingRestore ?: return@task
        pendingRestore = null
        phase = "正在恢复备份"
        library = call(obj("action" to "restore","backup" to checked.json)) as JSONObject
        grants = emptySet()
        queued = ""; draft = ""; focusTurn = ""
        activate(JSONObject()); navigation.reset()
        withContext(Dispatchers.IO) { vault.clear() }
        notice = "已恢复，请重新填写密钥"
    }
    private suspend fun inspectImport(kind: String, bytes: ByteArray) {
        val request = withContext(Dispatchers.Default) {
            obj("action" to "inspect","kind" to kind,"bytes" to Base64.encodeToString(bytes,Base64.NO_WRAP),
                "card" to save.str("card"))
        }
        inspection = call(request) as JSONObject
        imported = request
    }
    fun cancelImport() { imported = null; inspection = null }
    fun acceptImport() = task {
        val req = checkNotNull(imported)
        cancelImport()
        val result = call(req.put("action","import")) as JSONObject
        refresh()
        if (result.has("session")) {
            activate(call(obj("action" to "open","id" to result.str("session"))) as JSONObject)
            navigation.push(AppRoute.Conversation)
        }
        notice = "已导入并保存原件"
    }
    fun exportItem(uri: Uri, id: String, original: Boolean) = task {
        val file = call(obj("action" to "export","id" to id,"original" to original)) as JSONObject
        withContext(Dispatchers.IO) {
            val bytes = Base64.decode(file.str("bytes"),Base64.DEFAULT)
            checkNotNull(app.contentResolver.openOutputStream(uri,"wt")).use { it.write(bytes) }
        }
        notice = "文件已导出"
    }
    fun command(line: String) = task {
        val result = call(request("command").put("text",line)) as JSONObject
        activate(result)
        draft = result.str("draft")
        refresh()
    }
    fun showComponents(done: (String)->Unit) = task {
        done((call(request("components")) as JSONArray).toString(2))
    }
    fun migrationBackup(): java.io.File? {
        val db = app.getDatabasePath("tavern.db")
        return db.parentFile?.listFiles()?.filter {
            it.isFile && it.name.startsWith(db.name+".before-v") && it.name.endsWith(".sqlite")
        }?.maxByOrNull { it.lastModified() }
    }
    fun exportMigrationBackup(uri: Uri) = task {
        withContext(Dispatchers.IO) {
            val file = checkNotNull(migrationBackup())
            file.inputStream().use { input ->
                checkNotNull(app.contentResolver.openOutputStream(uri,"wt")).use { input.copyTo(it) }
            }
        }
        notice = "已导出升级前数据库，请妥善保管"
    }
    fun export(uri: Uri) = task {
        val backup = call(obj("action" to "backup","as_json" to true)) as String
        withContext(Dispatchers.IO) {
            val bytes = backup.toByteArray()
            require(bytes.size <= 64*1024*1024) { "备份超过当前恢复上限 64 MiB" }
            checkNotNull(app.contentResolver.openOutputStream(uri,"wt")).use { it.write(bytes) }
        }
        notice = "备份完成，未包含模型密钥"
    }
    override fun onCleared() { core.stop(); super.onCleared() }
}

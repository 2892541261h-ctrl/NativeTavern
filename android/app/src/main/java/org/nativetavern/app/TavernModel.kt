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
    child("body").str("scriptName").ifBlank { str("kind") + " · " + str("id").take(6) }
}
internal fun JSONObject.cloneJson() = JSONObject(toString())
internal fun decode(raw: String): Any {
    val response = JSONObject(raw)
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
    var notice by mutableStateOf("")
    var page by mutableIntStateOf(0)
    var chat by mutableStateOf(false)
    var focusTurn by mutableStateOf("")
    var debug by mutableStateOf("")
    var skipRequested by mutableStateOf(false)
    var grants by mutableStateOf(setOf<String>())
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
        task {
            refresh()
            if (library.rows("library").isEmpty()) {
                for (kind in listOf("card","book","preset","persona")) {
                    val body = withContext(Dispatchers.IO) {
                        JSONObject(app.assets.open("$kind.json").bufferedReader().use { it.readText() })
                    }
                    call(obj("action" to "put", "kind" to kind, "body" to body))
                }
                refresh()
            }
        }
    }
    fun put(kind: String, body: JSONObject, id: String = "", secret: String? = null) = task {
        val result = call(obj("action" to "put","kind" to kind,"body" to body,"id" to id)) as JSONObject
        if (kind == "connection" && secret != null) withContext(Dispatchers.IO) { vault.write(result.str("id"), body.str("url"), secret) }
        if (kind == "card") revoke(id)
        refresh()
        if (kind == "preset" && id.isNotEmpty() && id == save.str("preset")) {
            activate(call(request("open")) as JSONObject)
        }
        debug = ""
        notice = "已保存"
    }
    private fun activate(view: JSONObject) {
        if (save.str("id") != view.child("save").str("id")) {
            queued = ""; draft = ""; focusTurn = ""
        }
        session = view
        if (view.str("display_error").isNotEmpty()) notice = view.str("display_error")
        lastEvent = ""
        debug = ""
    }
    fun open(id: String, focus: String = "") = task {
        activate(call(obj("action" to "open","id" to id)) as JSONObject)
        focusTurn = focus
        chat = true; page = 0
    }
    fun create(options: JSONObject) = task {
        activate(call(options.put("action","create")) as JSONObject)
        refresh(); chat = true; page = 0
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
    private suspend fun generate(action: String, text: String = "") {
        val sim = action == "simulate"
        phase = if (sim) "推演中" else "生成中"
        stream = ""
        val id = settings.str(if (sim) "simulation" else "chat")
        val req = request(action).put("connection",id).put("text",text)
        val response = withContext(Dispatchers.IO) {
            val key = if (id.isBlank()) "" else vault.read(id,entry(id).child("body").str("url"))
            decode(core.generate(req.toString(), key, object : Listener {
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
    fun grant(origin: String) { grants = grants + (save.str("card") + "|" + origin) }
    fun authorized(origin: String) = (save.str("card") + "|" + origin) in grants
    fun read(uri: Uri, kind: String) = task {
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
            val backup = withContext(Dispatchers.Default) { JSONObject(String(bytes,Charsets.UTF_8)) }
            library = call(obj("action" to "restore","backup" to backup)) as JSONObject
            grants = emptySet()
            activate(JSONObject()); chat = false; page = 0
            withContext(Dispatchers.IO) { vault.clear() }
            notice = "已恢复，请重新填写密钥"
        } else {
            val request = withContext(Dispatchers.Default) {
                obj("action" to "inspect","kind" to kind,"bytes" to Base64.encodeToString(bytes,Base64.NO_WRAP),
                    "card" to save.str("card"))
            }
            inspection = call(request) as JSONObject
            imported = request
        }
    }
    fun cancelImport() { imported = null; inspection = null }
    fun acceptImport() = task {
        val req = checkNotNull(imported)
        cancelImport()
        val result = call(req.put("action","import")) as JSONObject
        refresh()
        if (result.has("session")) {
            activate(call(obj("action" to "open","id" to result.str("session"))) as JSONObject)
            chat = true; page = 0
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
        val backup = call(obj("action" to "backup"))
        withContext(Dispatchers.IO) {
            val bytes = backup.toString().toByteArray()
            require(bytes.size <= 64*1024*1024) { "备份超过当前恢复上限 64 MiB" }
            checkNotNull(app.contentResolver.openOutputStream(uri,"wt")).use { it.write(bytes) }
        }
        notice = "备份完成，未包含模型密钥"
    }
    override fun onCleared() { core.stop(); super.onCleared() }
}

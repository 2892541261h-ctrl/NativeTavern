package org.nativetavern.app

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import org.json.JSONObject

@Composable
internal fun StoryRow(vm: TavernModel, story: JSONObject) {
    val character = vm.entry(story.str("card")).title().ifBlank { "角色卡已缺失" }
    ContentRow((if (story.optBoolean("favorite")) "★ " else "") + story.str("name"),
        story.str("last").ifBlank { "尚未开始" },
        "$character · ${story.optInt("count")} 条消息" + if (story.optBoolean("pending")) " · 待推演" else "") { vm.open(story.str("id")) }
}

@Composable
internal fun StoriesScreen(vm: TavernModel) {
    val browse = vm.navigation.stories
    val query = browse.query
    val results by produceState(obj("loading" to query.isNotBlank()), query, vm.library) {
        value = obj("loading" to query.isNotBlank())
        try { value = vm.searchAll(query) }
        catch (e: CancellationException) { throw e }
        catch (e: Exception) { value = obj("error" to (e.message ?: "搜索失败")) }
    }
    val stories = vm.library.rows("saves").filter {
        (!browse.favoritesOnly || it.optBoolean("favorite")) && (browse.characterId.isBlank() || it.str("card") == browse.characterId)
    }
    val matches = results.rows("stories").filter { hit -> stories.any { it.str("id") == hit.str("id") } }
    val documents = results.rows("documents")
    Column {
        DestinationHeader("故事", "那些还在继续的片刻") {
            FilledIconButton(onClick = { vm.navigation.showArea(AppArea.Characters) }) { Icon(Icons.Outlined.Add, "开启新故事") }
        }
        Column(Modifier.padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            ScreenSearch(query, "搜索故事、对话和资料") { browse.query = it; browse.listIndex = 0; browse.listOffset = 0 }
            Tools {
                FilterChip(browse.favoritesOnly, { browse.favoritesOnly = !browse.favoritesOnly }, label = { Text("仅收藏") })
                Picker("角色", listOf("" to "全部角色") + vm.entries("card").map { it.str("id") to it.title() }, browse.characterId) { browse.characterId = it }
            }
        }
        LazyColumn(Modifier.fillMaxSize(), state = rememberBrowseListState(browse), contentPadding = PaddingValues(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (query.isBlank()) {
                if (stories.isEmpty()) item {
                    EmptyState(if (browse.favoritesOnly || browse.characterId.isNotBlank()) "没有符合条件的故事" else "下一页，由你开启",
                        "导入或创建一个角色，开启属于你的故事。") {
                        Button(onClick = { vm.navigation.showArea(AppArea.Characters) }) { Text("去看看角色") }
                    }
                }
                items(stories, key = { it.str("id") }) { StoryRow(vm, it) }
            } else {
                if (results.optBoolean("loading")) item { LinearProgressIndicator(Modifier.fillMaxWidth()) }
                if (results.str("error").isNotBlank()) item { Text(results.str("error"), color = MaterialTheme.colorScheme.error) }
                matches.groupBy { it.str("card") }.forEach { (card, group) ->
                    item(key = "group:$card") { Text(vm.entry(card).title().ifBlank { "角色卡已缺失" }, style = MaterialTheme.typography.titleMedium) }
                    group.forEach { result ->
                        item(key = result.str("id")) {
                            Section(result.str("name"), "故事 · ${result.rows("hits").size} 处对话命中") {
                                val hits = result.rows("hits")
                                if (hits.isEmpty()) TextButton(onClick = { vm.open(result.str("id")) }) { Text("打开故事") }
                                val expanded = result.str("id") in browse.expanded
                                (if (expanded) hits else hits.take(2)).forEach { hit ->
                                    Surface(onClick = { vm.open(result.str("id"), hit.str("turn")) },
                                        color = MaterialTheme.colorScheme.surface, shape = MaterialTheme.shapes.medium) {
                                        Text(hit.str("snippet"), Modifier.fillMaxWidth().padding(12.dp), style = MaterialTheme.typography.bodyMedium)
                                    }
                                }
                                if (hits.size > 2) TextButton(onClick = {
                                    browse.expanded = if (expanded) browse.expanded - result.str("id") else browse.expanded + result.str("id")
                                }) { Text(if (expanded) "收起结果" else "查看其余 ${hits.size - 2} 处命中") }
                            }
                        }
                    }
                }
                if (documents.isNotEmpty()) item { Text("相关资料 · ${documents.size}", style = MaterialTheme.typography.titleMedium) }
                items(documents, key = { "document:" + it.str("id") }) { result ->
                    val item = vm.entry(result.str("id"))
                    ContentRow(result.str("name"), result.str("snippet"), when (result.str("kind")) {
                        "card" -> "角色"; "book" -> "世界书"; "preset" -> "提示词预设"; "persona" -> "玩家人设"
                        "regex" -> "独立正则"; "script" -> "助手脚本"; "quick" -> "快捷回复"; else -> "自定义宏"
                    }) {
                        if (result.str("kind") == "card") vm.navigation.push(AppRoute.Character(result.str("id")))
                        else vm.editDocument(result.str("kind"), item)
                    }
                }
                if (!results.optBoolean("loading") && results.str("error").isBlank() && matches.isEmpty() && documents.isEmpty()) item {
                    EmptyState("没有找到相关内容", "仅搜索可见消息和当前选中的候选回复，试试其他关键词。")
                }
            }
        }
    }
}

package org.nativetavern.app

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray
import org.json.JSONObject

internal fun newCharacter() = obj("body" to obj("spec" to "chara_card_v3", "spec_version" to "3.0",
    "data" to obj("name" to "新角色", "personality" to "", "description" to "", "scenario" to "", "first_mes" to "",
        "tags" to JSONArray(), "alternate_greetings" to JSONArray())))

@Composable
internal fun CharacterCover(item: JSONObject, modifier: Modifier = Modifier) {
    val avatar = item.child("body").str("_avatar_png")
    val bitmap = remember(avatar) {
        if (avatar.isBlank()) null else runCatching {
            val bytes = Base64.decode(avatar, Base64.DEFAULT)
            val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
            options.inSampleSize = (maxOf(options.outWidth, options.outHeight) / 480).coerceAtLeast(1)
            options.inJustDecodeBounds = false
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)?.asImageBitmap()
        }.getOrNull()
    }
    Surface(modifier, color = MaterialTheme.colorScheme.primaryContainer, shape = RoundedCornerShape(14.dp)) {
        if (bitmap != null) Image(bitmap, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        else Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(item.title().take(1), fontSize = 44.sp, fontFamily = FontFamily.Serif,
                color = MaterialTheme.colorScheme.onPrimaryContainer)
        }
    }
}

@Composable
internal fun CharactersScreen(vm: TavernModel) {
    val browse = vm.navigation.characters
    val configuration = LocalConfiguration.current
    val columns = if (configuration.fontScale >= 1.3f || configuration.screenWidthDp < 340) 1
        else (configuration.screenWidthDp / 180).coerceIn(2, 5)
    val cards = vm.entries("card").filter {
        (it.title() + it.child("body").data().optJSONArray("tags")?.toString().orEmpty()).contains(browse.query, true)
    }.let { if (browse.category == "name") it.sortedBy { card -> card.title() } else it }
    val allStories = vm.library.rows("saves")
    val list = rememberLazyGridState(browse.listIndex, browse.listOffset)
    LaunchedEffect(list) {
        snapshotFlow { list.firstVisibleItemIndex to list.firstVisibleItemScrollOffset }.collect { (index, offset) ->
            browse.listIndex = index; browse.listOffset = offset
        }
    }
    Column {
        DestinationHeader("角色", "每个故事，都从一次相遇开始") {
            ImportButton(vm, "card")
            FilledIconButton(onClick = { vm.editDocument("card", newCharacter()) }, enabled = !vm.busy) {
                Icon(Icons.Outlined.Add, "创建角色")
            }
        }
        LazyVerticalGrid(GridCells.Fixed(columns), state = list, contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 20.dp),
            horizontalArrangement = Arrangement.spacedBy(14.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            item(span = { GridItemSpan(maxLineSpan) }) { ScreenSearch(browse.query, "搜索角色名称、标签") { browse.query = it } }
            if (browse.query.isBlank() && allStories.isNotEmpty()) item(span = { GridItemSpan(maxLineSpan) }) {
                val recent = allStories.first()
                ContentRow(recent.str("name"), recent.str("last").ifBlank { "故事正等你继续" }, "继续上次故事") { vm.open(recent.str("id")) }
            }
            item(span = { GridItemSpan(maxLineSpan) }) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("我的角色 · ${cards.size}", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                    Picker("排序", listOf("recent" to "最近导入", "name" to "名称"), browse.category.takeIf { it == "name" } ?: "recent") { browse.category = it }
                }
            }
            if (cards.isEmpty()) item(span = { GridItemSpan(maxLineSpan) }) {
                EmptyState(if (browse.query.isBlank()) "与第一个角色相遇" else "没有找到这个角色",
                    if (browse.query.isBlank()) "导入 JSON、PNG 或 CHARX 文件，\n也可以创建一张空白角色卡。" else "试试别的名字或标签") {
                    if (browse.query.isBlank()) Button(onClick = { vm.editDocument("card", newCharacter()) }) { Text("创建空白角色") }
                }
            }
            items(cards, key = { it.str("id") }) { item ->
                val data = item.child("body").data()
                Surface(onClick = { vm.navigation.push(AppRoute.Character(item.str("id"))) }, shape = RoundedCornerShape(18.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerLow) {
                    Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        CharacterCover(item, Modifier.fillMaxWidth().aspectRatio(if (columns == 1) 1.8f else 0.92f))
                        Column(Modifier.padding(horizontal = 3.dp, vertical = 4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(item.title(), style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(data.str("description").ifBlank { "尚未填写角色描述" }, maxLines = 2, overflow = TextOverflow.Ellipsis,
                                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Hint("${allStories.count { it.str("card") == item.str("id") }} 个故事")
                        }
                    }
                }
            }
        }
    }
}

@Composable
internal fun CharacterScreen(vm: TavernModel, id: String) {
    val item = vm.entry(id)
    var start by remember(id) { mutableStateOf(false) }
    val stories = vm.library.rows("saves").filter { it.str("card") == id }
    Column {
        DestinationHeader(item.title().ifBlank { "角色已缺失" }, "角色资料", { vm.navigation.back() })
        if (item.str("id").isBlank()) {
            EmptyState("找不到这张角色卡", "已有故事仍可从故事页打开。")
        } else LazyColumn(contentPadding = PaddingValues(20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            item {
                Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
                    CharacterCover(item, Modifier.width(90.dp).height(116.dp))
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        val tags = item.child("body").data().optJSONArray("tags")
                        Hint(tags?.let { a -> List(a.length()) { a.optString(it) }.joinToString(" · ") }.orEmpty().ifBlank { "未设置标签" })
                        Button(onClick = { start = true }, enabled = !vm.busy) { Text("开启新故事") }
                    }
                }
            }
            item {
                Text(item.child("body").data().str("description").ifBlank { "尚未填写角色描述" }, style = MaterialTheme.typography.bodyLarge)
                Tools { Action("编辑角色") { vm.editDocument("card", item) }; ExportControls(vm, item) }
            }
            item { Text("随卡内容", style = MaterialTheme.typography.titleMedium) }
            item {
                val data = item.child("body").data()
                val book = data.child("character_book")
                val entries = book.opt("entries")
                val count = when (entries) { is JSONArray -> entries.length(); is JSONObject -> entries.length(); else -> 0 }
                val rules = data.child("extensions").optJSONArray("regex_scripts")
                ContentRow("内嵌正则 · ${rules?.length() ?: 0} 条", "保留每条规则的启停状态；新故事默认加载", "来源 · 当前角色卡") {
                    vm.navigation.push(AppRoute.EmbeddedRegex(id))
                }
                Spacer(Modifier.height(8.dp))
                ContentRow("内嵌世界书 · $count 条", "与角色卡一起保存", "来源 · 当前角色卡") { vm.navigation.push(AppRoute.EmbeddedBook(id)) }
                Spacer(Modifier.height(8.dp))
                val scripts = cardScripts(item)
                ContentRow("助手脚本 · ${scripts.size} 项", "查看源码、启用状态与实际授权", "来源 · 当前角色卡") {
                    vm.navigation.extensions.characterId = id
                    vm.navigation.extensions.category = "script"
                    vm.navigation.showArea(AppArea.Extensions)
                }
            }
            item { Text("关联故事 · ${stories.size}", style = MaterialTheme.typography.titleMedium) }
            if (stories.isEmpty()) item { Hint("还没有故事。准备好时，就从一次相遇开始。") }
            items(stories, key = { it.str("id") }) { story -> StoryRow(vm, story) }
        }
    }
    if (start) Options(vm, item) { start = false }
}

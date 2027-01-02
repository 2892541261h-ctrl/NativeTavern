package org.nativetavern.app

import androidx.compose.runtime.*
import org.json.JSONObject

internal enum class AppArea(val label: String, val icon: Int) {
    Characters("角色", R.drawable.ic_people),
    Stories("故事", R.drawable.ic_book),
    Materials("资料", R.drawable.ic_folder),
    Extensions("扩展", R.drawable.ic_extension),
    Settings("设置", R.drawable.ic_tune)
}

internal sealed interface AppRoute {
    data object Home : AppRoute
    data class Character(val id: String) : AppRoute
    data class Document(val kind: String, val item: JSONObject) : AppRoute
    data class EmbeddedRegex(val card: String) : AppRoute
    data class EmbeddedBook(val card: String) : AppRoute
    data object Conversation : AppRoute
    data object Workbench : AppRoute
}

@Stable
internal class BrowseState {
    var query by mutableStateOf("")
    var favoritesOnly by mutableStateOf(false)
    var characterId by mutableStateOf("")
    var category by mutableStateOf("book")
    var expanded by mutableStateOf(setOf<String>())
    var listIndex by mutableIntStateOf(0)
    var listOffset by mutableIntStateOf(0)

    fun reset() {
        query = ""; favoritesOnly = false; characterId = ""; category = "book"
        expanded = emptySet(); listIndex = 0; listOffset = 0
    }
}

@Stable
internal class TavernNavigation {
    private data class Entry(val area: AppArea, val route: AppRoute)
    private val stack = mutableStateListOf<Entry>()
    var area by mutableStateOf(AppArea.Characters)
        private set
    var route by mutableStateOf<AppRoute>(AppRoute.Home)
        private set
    val characters = BrowseState()
    val stories = BrowseState()
    val materials = BrowseState()
    val extensions = BrowseState()
    val readingPositions = mutableStateMapOf<String, Pair<Int, Int>>()
    var settingsSection by mutableStateOf("")
    var workbenchTab by mutableIntStateOf(0)
    val canGoBack get() = stack.isNotEmpty() || route != AppRoute.Home || area != AppArea.Characters

    fun showArea(next: AppArea) {
        area = next
        route = AppRoute.Home
        stack.clear()
    }

    fun push(next: AppRoute) {
        if (route == next) return
        stack.add(Entry(area, route))
        route = next
    }

    fun back(): Boolean {
        if (stack.isNotEmpty()) {
            val previous = stack.removeAt(stack.lastIndex)
            area = previous.area
            route = previous.route
        } else if (route != AppRoute.Home) {
            route = AppRoute.Home
        } else if (area != AppArea.Characters) {
            area = AppArea.Characters
        } else return false
        return true
    }

    fun reset() {
        showArea(AppArea.Characters)
        characters.reset(); stories.reset(); materials.reset(); extensions.reset()
        readingPositions.clear()
        settingsSection = ""; workbenchTab = 0
    }
}

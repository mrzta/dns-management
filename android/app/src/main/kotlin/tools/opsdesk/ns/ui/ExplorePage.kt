package tools.opsdesk.ns.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.clickable
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import tools.opsdesk.ns.AppModel
import tools.opsdesk.ns.CoreException
import tools.opsdesk.ns.ErrorLog
import tools.opsdesk.ns.Session
import tools.opsdesk.ns.at
import tools.opsdesk.ns.bool
import tools.opsdesk.ns.json
import tools.opsdesk.ns.list
import tools.opsdesk.ns.text
import tools.opsdesk.ns.words

private val Indented = Json { prettyPrint = true }
fun pretty(value: JsonElement?) = value?.let { Indented.encodeToString(JsonElement.serializer(), it) } ?: "Nothing"

private fun JsonElement.verb() = when (text("method")) { "GET" -> "View"; "POST" -> "Add or run"; "DELETE" -> "Delete"; else -> "Change" }
private fun JsonElement.scope() = text("path").orEmpty().let { if (it.startsWith("/zones")) 0 else if (it.startsWith("/accounts")) 1 else 2 }
private val SCOPES = listOf("For a domain", "For your account", "General")

/** Cloudflare's full list of features. A phone shows one step at a time: a group, its actions, one action. */
class ExplorePage(private val app: AppModel) : Page() {
    private class Item(val title: String, val detail: String, val group: String? = null, val operation: JsonElement? = null)

    private val session = app.session!!
    private var operations by mutableStateOf(emptyList<JsonElement>())
    private val find = TextFieldState()
    private var group by mutableStateOf<String?>(null)
    private var form by mutableStateOf<Form?>(null)

    override fun back(): Boolean {
        if (form != null) form = null else if (group != null) group = null else return false
        return true
    }

    private fun shown(): List<Item> {
        val typed = find.text.trim().split(' ').filter { it.isNotEmpty() }
        if (group == null && typed.isEmpty()) return operations.groupBy { it.text("group").orEmpty() }.entries
            .sortedWith(compareBy({ (_, all) -> all.minOf { it.scope() } }, { it.key.lowercase() }))
            .map { (name, all) -> Item(words(name), "${SCOPES[all.minOf { it.scope() }]}, ${count(all.size, "action")}", group = name) }
        return operations.filter { o -> (group == null || o.text("group") == group) && "${o.text("title")} ${o.text("group")} ${o.text("path")}".let { all -> typed.all { all.contains(it, true) } } }
            .sortedByDescending { it.text("title").orEmpty().contains(find.text.trim(), true) }.take(MOST)
            .map { Item(it.text("title").orEmpty(), if (group == null) "${it.verb()}, ${it.text("group")}" else it.verb(), operation = it) }
    }

    @Composable
    override fun Show() {
        OnOpen {
            try {
                operations = Session.catalog()
            } catch (e: Exception) {
                notice = Notice(e.words(), Severity.ERROR)
            }
        }
        form?.let { return Ask(it) }
        val items = remember(operations, find.text.toString(), group) { shown() }
        Scrolling(gap = 0) {
            item {
                PageTitle(
                    "All features (advanced)",
                    summary = "Cloudflare's full list of features, for people who know what they need. Viewing is always safe, and every change asks you first. Results appear as Cloudflare sends them. Plans, payments and domain purchases are only on Cloudflare's website.",
                )
            }
            item { TextBox(find, Modifier.padding(top = 12.dp, bottom = 4.dp), name = "Search features", example = "Search, such as firewall or redirect") }
            if (group != null) item { Hyperlink("Back to all features") { group = null } }
            if (operations.isEmpty()) item { ProgressRing() }
            items(items) { item ->
                Line(item) {
                    group = item.group ?: group
                    form = item.operation?.let { Form(it) }
                }
            }
        }
    }

    @Composable
    private fun Line(item: Item, onClick: () -> Unit) {
        val source = remember { MutableInteractionSource() }
        val pressed by source.collectIsPressedAsState()
        Column(
            Modifier.fillMaxWidth().clip(ControlShape).background(if (pressed) colours.subtle else Color.Transparent).focusOutline(source).clickable(source, null, role = Role.Button, onClick = onClick)
                .defaultMinSize(minHeight = 48.dp).padding(horizontal = 8.dp, vertical = 8.dp),
        ) {
            Words(item.title)
            Quiet(item.detail, style = Type.caption)
        }
    }

    // ---- One action ------------------------------------------------------------------------

    /** What was filled in for one action, and its result. */
    private inner class Form(val operation: JsonElement) {
        val path = operation.text("path").orEmpty()
        val readOnly = operation.text("method") == "GET"
        val body = if ("body" in (operation as JsonObject)) TextFieldState(pretty(operation.at("body"))) else null
        var running by mutableStateOf(false)
        var problem by mutableStateOf<String?>(null)
        var reply by mutableStateOf<JsonElement?>(null)
        val names = Regex("\\{([^}]+)\\}").findAll(path).map { it.groupValues[1] }.distinct().toList()

        /** What a part of the path can be, as names and ids, when the app knows. */
        val choices: Map<String, List<Pair<String, String>>> = names.associateWith { name ->
            if (path.startsWith("/zones/{$name}")) session.zones.map { it.name to it.id }
            else if (path.startsWith("/accounts/{$name}")) session.zones.filter { it.accountId.isNotEmpty() }.map { it.accountName to it.accountId }.distinct()
            else null
        }.filterValues { it != null }.mapValues { it.value!! }

        /** The ids picked from those. */
        val picked = mutableStateMapOf<String, String>().apply { for ((name, all) in choices) put(name, all.firstOrNull()?.second.orEmpty()) }
        val typed = names.filter { it !in choices }.associateWith { TextFieldState() }
        val query = operation.list("query").associate { it.text("name").orEmpty() to TextFieldState() }

        private fun read(boxes: Map<String, TextFieldState>) = boxes.map { (name, box) -> name to box.text.toString() }

        fun run() {
            running = true
            problem = null
            reply = null
            app.scope.launch {
                try {
                    val send = body?.text?.toString()?.takeIf { it.isNotBlank() }?.let { Json.parseToJsonElement(it) }
                    if (readOnly || review()) reply = session.ask(
                        "request", "method" to operation.text("method"), "path" to path, "params" to json(*(picked.toList() + read(typed)).toTypedArray()), "query" to json(*read(query).toTypedArray()), "body" to send,
                    )
                } catch (_: SerializationException) {
                    problem = "The details aren't valid JSON. Check for a missing quote, comma or bracket."
                } catch (e: Exception) {
                    problem = e.words()
                    if (e !is CoreException) ErrorLog.write("all features", e)
                }
                running = false
            }
        }

        private suspend fun review(): Boolean {
            val where = names.joinToString("") { name ->
                val chosen = choices[name]?.find { it.second == picked[name] }?.first ?: typed[name]?.text ?: ""
                "${if (path.startsWith("/zones/{$name}")) "Domain" else if (name in choices) "Account" else words(name)}: $chosen\n"
            }
            val delete = operation.text("method") == "DELETE"
            return app.page === this@ExplorePage && app.dialogs.confirm(
                session.account, "${operation.text("title")}?", "$where\n${body?.text ?: ""}\n\nThis changes your live Cloudflare account, and some features cost extra.".trim(),
                if (delete) "Delete" else "Make this change", if (delete) "I understand this can't be undone automatically." else null,
            )
        }
    }

    @Composable
    private fun Ask(form: Form) = Scrolling {
        val narrow = Modifier.widthIn(max = 640.dp)
        item { Hyperlink("Back") { back() } }
        item { Heading(form.operation.text("title").orEmpty()) }
        form.operation.text("help")?.let { item { Quiet(it) } }
        form.operation.list("needs").takeIf { it.isNotEmpty() }?.let { needs -> item { Quiet("Needs one of these permissions: ${needs.joinToString(", ") { (it as JsonPrimitive).content }}") } }
        if (form.operation.bool("upload") == true) {
            item { Quiet("This needs a file, which the app can't send yet. Use the Cloudflare website for it.") }
            return@Scrolling
        }
        items(form.names) { name ->
            val choices = form.choices[name]
            if (choices == null) TextBox(form.typed.getValue(name), narrow, header = words(name), options = KeyboardOptions(autoCorrectEnabled = false))
            else ComboBox(choices.map { it.first }, choices.indexOfFirst { it.second == form.picked[name] }, { form.picked[name] = choices[it].second }, narrow, header = if (form.path.startsWith("/zones")) "Domain" else "Account")
        }
        val (needed, optional) = form.operation.list("query").partition { it.bool("required") == true }
        val field = @Composable { option: JsonElement ->
            val name = option.text("name").orEmpty()
            TextBox(form.query.getValue(name), narrow, header = words(name), example = option.text("help").orEmpty(), options = KeyboardOptions(autoCorrectEnabled = false))
        }
        items(needed) { field(it) }
        if (optional.isNotEmpty()) item { Expander("More options") { Column(verticalArrangement = Arrangement.spacedBy(12.dp)) { for (option in optional) field(option) } } }
        form.body?.let { body -> item { TextBox(body, header = "Details to send (JSON). Replace the example values with your own.", lines = 24, code = true, options = KeyboardOptions(autoCorrectEnabled = false)) } }
        item { Button(if (form.readOnly) "View" else "Review", accent = true, enabled = !form.running) { form.run() } }
        if (form.running) item { ProgressRing() }
        form.problem?.let { item { InfoBar(Severity.ERROR, it) } }
        form.reply?.let { reply ->
            val result = reply.at("result")
            item { Words(if (result is JsonArray) (if (result.isEmpty()) "Nothing set up yet." else "${reply.at("result_info").text("total_count") ?: result.size} found.") else if (form.readOnly) "Loaded." else "Done.", style = Type.strong) }
            if (result != null && (result as? JsonArray)?.isEmpty() != true) item {
                val text = remember(result) { TextFieldState(pretty(result).let { if (it.length > LONGEST) it.take(LONGEST) + "\n... shortened" else it }) }
                TextBox(text, header = "Result", lines = 30, code = true, readOnly = true)
            }
        }
    }

    private companion object {
        const val MOST = 300
        const val LONGEST = 50_000
    }
}

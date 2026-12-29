package tools.opsdesk.ns.ui

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import tools.opsdesk.ns.Zone
import tools.opsdesk.ns.at
import tools.opsdesk.ns.bool
import tools.opsdesk.ns.list
import tools.opsdesk.ns.number
import tools.opsdesk.ns.text
import java.text.DateFormat
import java.util.Date

/** A DNS record as shown in lists. */
class Row(val json: JsonElement, val zone: Zone) {
    val id = json.text("id").orEmpty()
    val type = json.text("type").orEmpty()
    val fullName = json.text("name").orEmpty()
    val name = shortName(fullName, zone.dnsName)
    val value = (if (type == "MX") json.text("priority")?.let { "$it " }.orEmpty() else "") + json.text("content").orEmpty()
    val ttl = ttlText(json.number("ttl") ?: 1)
    val proxy = if (json.bool("proxied") == true) "Proxied" else "DNS only"
    val note = json.text("comment").orEmpty()
    val canProxy = type in PROXIED

    /** One line that says which record this is. */
    val line get() = "$type $name  ${if (value.length > 80) value.take(80) + "..." else value}"
}

val PROXIED = setOf("A", "AAAA", "CNAME")

fun shortName(name: String, zone: String) = if (name == zone) "@" else if (name.endsWith(".$zone", ignoreCase = true)) name.dropLast(zone.length + 1) else name

fun ttlText(seconds: Long) = when {
    seconds == 1L -> "Auto"
    seconds < 60 -> "$seconds sec"
    seconds % 86400 == 0L -> "${seconds / 86400} day"
    seconds % 3600 == 0L -> "${seconds / 3600} hr"
    seconds % 60 == 0L -> "${seconds / 60} min"
    else -> "$seconds sec"
}

/** One line for each difference the core found. */
fun changeLines(changes: List<JsonElement>) = changes.joinToString("\n") { "${it.text("label")}: ${it.text("from")}  →  ${it.text("to")}" }

/** Every change in a set, one after the other. */
fun diffLines(diff: JsonElement?, zone: Zone, add: String, change: String, remove: String) =
    diff.list("remove").map { "$remove  ${Row(it, zone).line}" } +
        diff.list("change").map { "$change  ${Row(it.at("from") ?: JsonNull, zone).line}\n${changeLines(it.list("changes"))}" } +
        diff.list("add").map { "$add  ${Row(it, zone).line}" }

fun count(n: Int, what: String) = "$n $what${if (n == 1) "" else "s"}"

fun words(id: String) = id.replaceFirstChar { it.uppercase() }.replace('_', ' ')

/** Turns any Cloudflare reply into readable lines. */
fun describe(data: JsonElement?): String = when (data) {
    null, JsonNull -> "Not set"
    is JsonPrimitive -> data.content
    is JsonArray -> if (data.isEmpty()) "Nothing set up yet" else data.joinToString("\n") { item ->
        if (item is JsonObject) listOf("name", "description", "pattern", "id").firstNotNullOfOrNull { item.text(it) } ?: "Item" else describe(item)
    }
    is JsonObject -> if (data.isEmpty()) "Nothing set up yet" else data.filterValues { it is JsonPrimitive && it !is JsonNull }.entries.joinToString("\n") { "${words(it.key)}: ${describe(it.value)}" }
}

fun shortTime(time: Long?): String = DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.SHORT).format(Date(time ?: 0))
fun longTime(time: Long?): String = DateFormat.getDateTimeInstance(DateFormat.LONG, DateFormat.SHORT).format(Date(time ?: 0))

package tools.opsdesk.ns

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.longOrNull

/** An error whose message is written for the person using the app. */
class CoreException(val kind: String, message: String) : Exception(message)

/** Calls the Rust core that the Windows app also uses: JSON in, JSON out. */
internal object Core {
    init {
        System.loadLibrary("dnscore")
    }

    @JvmStatic
    private external fun call(session: Long, input: ByteArray): ByteArray

    fun ask(session: Long, op: String, vararg args: Pair<String, Any?>): JsonElement {
        val reply = Json.parseToJsonElement(call(session, json("op" to op, *args).toString().encodeToByteArray()).decodeToString())
        if (reply.bool("ok") != true) throw CoreException(reply.text("kind").orEmpty(), reply.text("message").orEmpty())
        return reply.at("result") ?: JsonNull
    }
}

// ---- JSON ----------------------------------------------------------------------

fun json(vararg fields: Pair<String, Any?>) = JsonObject(fields.associate { (name, value) -> name to toJson(value) })

private fun toJson(value: Any?): JsonElement = when (value) {
    null -> JsonNull
    is JsonElement -> value
    is String -> JsonPrimitive(value)
    is Boolean -> JsonPrimitive(value)
    is Number -> JsonPrimitive(value)
    is Iterable<*> -> JsonArray(value.map(::toJson))
    else -> error("Not JSON: ${value::class}")
}

/** The parts of a list. */
fun JsonElement?.items(): List<JsonElement> = this as? JsonArray ?: emptyList()

/** A field, or null when it is missing, null, or this isn't an object. */
fun JsonElement?.at(name: String): JsonElement? = (this as? JsonObject)?.get(name)?.takeUnless { it is JsonNull }
fun JsonElement?.text(name: String): String? = (at(name) as? JsonPrimitive)?.content
fun JsonElement?.bool(name: String): Boolean? = (at(name) as? JsonPrimitive)?.booleanOrNull
fun JsonElement?.number(name: String): Long? = (at(name) as? JsonPrimitive)?.longOrNull
fun JsonElement?.list(name: String): List<JsonElement> = at(name).items()

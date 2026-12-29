package tools.opsdesk.ns.ui

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.longOrNull
import tools.opsdesk.ns.Account
import tools.opsdesk.ns.AppModel
import tools.opsdesk.ns.CoreException
import tools.opsdesk.ns.ErrorLog
import tools.opsdesk.ns.R
import tools.opsdesk.ns.Session
import tools.opsdesk.ns.Zone
import tools.opsdesk.ns.at
import tools.opsdesk.ns.bool
import tools.opsdesk.ns.json
import tools.opsdesk.ns.number
import tools.opsdesk.ns.text
import tools.opsdesk.ns.words

private class Kind(val help: String, val value: String, val example: String)

private val KINDS = linkedMapOf(
    "A" to Kind("Points a name to a server's IPv4 address.", "IPv4 address", "192.0.2.1"),
    "AAAA" to Kind("Points a name to a server's IPv6 address.", "IPv6 address", "2001:db8::1"),
    "CNAME" to Kind("Makes a name an alias of another name.", "Target name", "host.example.com"),
    "MX" to Kind("Says which server receives email.", "Mail server", "mail.example.com"),
    "TXT" to Kind("Holds text, often to prove ownership or protect email.", "Text", "v=spf1 -all"),
    "NS" to Kind("Hands a subdomain to other nameservers.", "Nameserver", "ns1.example.com"),
    "CAA" to Kind("Limits who may issue certificates for this domain.", "", ""),
    "SRV" to Kind("Tells apps where to find a service, such as _sip._tcp.", "", ""),
)

/** Types made of several fields. The kind of each default decides how input is read. */
private val STRUCTURED = mapOf(
    "CAA" to json("flags" to 0, "tag" to "issue", "value" to ""),
    "SRV" to json("priority" to 10, "weight" to 5, "port" to 443, "target" to ""),
)

/** Names and values are typed exactly as they are. */
private val PLAIN = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false)

/** Adds or edits a record. The answer is the history entry, for Undo. */
@Composable
fun RecordDialog(app: AppModel, session: Session, zone: Zone, record: JsonElement?, isNew: Boolean, answer: (String?) -> Unit) {
    val first = record.text("type") ?: "A"
    val types = remember { KINDS.keys.toList().let { if (first in it) it else it + first } }
    val ttls = remember { listOf(1L, 60, 300, 3600, 86400).let { all -> (record.number("ttl") ?: 1).let { if (it in all) all else all + it } } }
    val firstName = remember { record.text("name")?.let { shortName(it, zone.dnsName) }.orEmpty() }
    var type by remember { mutableStateOf(first) }
    val name = rememberTextFieldState(firstName)
    val value = rememberTextFieldState(record.text("content").orEmpty())
    val priority = rememberTextFieldState(record.text("priority") ?: "10")
    var proxied by remember { mutableStateOf(record.bool("proxied") ?: false) }
    var ttl by remember { mutableIntStateOf(ttls.indexOf(record.number("ttl") ?: 1)) }
    val note = rememberTextFieldState(record.text("comment").orEmpty())
    var problem by remember { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }
    val fields = record.at("data") as? JsonObject ?: STRUCTURED[type]
    val data = remember(type) { fields.orEmpty().mapValues { (_, value) -> TextFieldState((value as? JsonPrimitive)?.content ?: value.toString()) } }

    // Until the name is edited, keep exactly what the record has, however odd it looks.
    val fullName = if (record != null && name.text.contentEquals(firstName)) record.text("name").orEmpty() else name.text.trim().toString().trimEnd('.').let { typed ->
        fun isIt(zone: String) = typed.equals(zone, ignoreCase = true)
        fun isIn(zone: String) = typed.endsWith(".$zone", ignoreCase = true)
        if (typed.isEmpty() || typed == "@" || isIt(zone.name) || isIt(zone.dnsName)) zone.name else if (isIn(zone.name) || isIn(zone.dnsName)) typed else "$typed.${zone.name}"
    }

    fun read(): JsonElement {
        val filled = mutableMapOf<String, Any?>("type" to type, "name" to fullName, "ttl" to ttls[ttl], "comment" to note.text.trim().toString())
        if (type in PROXIED) filled["proxied"] = proxied
        if (type == "MX") filled["priority"] = priority.text.trim().toString().toLongOrNull()
        if (fields == null) filled["content"] = value.text.toString()
        else filled["data"] = JsonObject(fields.mapValues { (name, default) ->
            val text = data[name]?.text?.trim()?.toString().orEmpty()
            if (text.isEmpty()) throw CoreException("Invalid", "Fill in \"${words(name)}\".")
            if (default !is JsonPrimitive || default.isString) JsonPrimitive(text)
            else JsonPrimitive(text.toLongOrNull() ?: throw CoreException("Invalid", "\"${words(name)}\" must be a number."))
        })
        return json(*filled.toList().toTypedArray())
    }

    fun save() {
        saving = true
        problem = null
        app.scope.launch {
            try {
                val reply = if (isNew) session.ask("create_record", "zone_id" to zone.id, "record" to read())
                else session.ask("update_record", "zone_id" to zone.id, "record_id" to record.text("id"), "record" to read(), "seen" to record.text("modified_on"))
                answer(reply.text("history_id"))
            } catch (e: Exception) {
                problem = e.words() // keep what they typed
                if (e !is CoreException) ErrorLog.write("saving a record", e)
            }
            saving = false
        }
    }

    ContentDialog(session.account, if (isNew) "Add record" else "Edit record", "Save", ::save, !saving, onClose = { if (!saving) answer(null) }) {
        problem?.let { InfoBar(Severity.ERROR, it) }
        ComboBox(types, types.indexOf(type), { type = types[it] }, header = "Type", enabled = isNew)
        val kind = KINDS[type] ?: Kind("", "Value", "")
        if (kind.help.isNotEmpty()) Quiet(kind.help)
        TextBox(name, header = "Name", example = "@ for the domain itself, or www", options = PLAIN)
        Quiet(fullName, style = Type.caption)
        if (fields == null) TextBox(value, header = kind.value, example = kind.example, lines = 5, options = PLAIN)
        else for ((field, default) in fields) {
            val number = default is JsonPrimitive && !default.isString && default.longOrNull != null
            TextBox(data.getValue(field), header = words(field), options = if (number) KeyboardOptions(keyboardType = KeyboardType.Number) else PLAIN)
        }
        if (type == "MX") NumberBox(priority, "Priority (lowest is tried first)", 0L..65535L)
        if (type in PROXIED) ToggleSwitch("Cloudflare proxy", proxied, { proxied = it }, onText = "On: hides your server and speeds up your site", offText = "Off: DNS only, for things like email, FTP and SSH")
        ComboBox(ttls.map { if (it == 1L) "Automatic (recommended)" else ttlText(it) }, ttl, { ttl = it }, header = "How long others remember this record (TTL)")
        TextBox(note, header = "Note (optional)", longest = 100)
    }
}

/** A number that can be typed, or changed one at a time. */
@Composable
private fun NumberBox(value: TextFieldState, header: String, range: LongRange) {
    val step = { by: Long -> value.setTextAndPlaceCursorAtEnd(((value.text.trim().toString().toLongOrNull() ?: range.first) + by).coerceIn(range).toString()) }
    TextBox(value, header = header, options = KeyboardOptions(keyboardType = KeyboardType.Number)) {
        Row {
            IconButton(R.drawable.ic_fluent_chevron_up_24_regular, "Higher") { step(1) }
            IconButton(R.drawable.ic_fluent_chevron_down_24_regular, "Lower") { step(-1) }
        }
    }
}

/** Asks where to copy records to. The answer is which domain, and whether values that point into this one should move too. */
@Composable
fun CopyDialog(account: Account?, what: String, from: String, targets: List<String>, answer: (Pair<Int, Boolean>?) -> Unit) {
    var target by remember { mutableIntStateOf(0) }
    var rewrite by remember { mutableStateOf(true) }
    ContentDialog(account, "Copy $what", "Review changes", { answer(target to rewrite) }, onClose = { answer(null) }) {
        ComboBox(targets, target, { target = it }, header = "Copy to")
        CheckBox("Where a value points to a name in $from, point it to the same name in the other domain", rewrite) { rewrite = it }
    }
}

/** The answer is true when the changes are fine, and false to open Restore. */
@Composable
fun OutsideDialog(account: Account?, zone: String, changes: String, answer: (Boolean?) -> Unit) = ContentDialog(
    account, "Changed outside this app: $zone", "These are fine", { answer(true) }, secondary = "Open Restore", onSecondary = { answer(false) }, close = "Decide later", highlightClose = true, onClose = { answer(null) },
) { SelectionContainer { Quiet(changes) } }

private class Field(val name: String, val header: String, val example: String, val where: String = "")

private val GOOGLE = listOf(
    Field("dkim", "DKIM key (optional)", "v=DKIM1; k=rsa; p=...", "Google Admin console: Apps, Google Workspace, Gmail, Authenticate email."),
    Field("verification", "Verification code (optional)", "google-site-verification=...", "Only needed if Google is still asking you to prove you own the domain."),
)
private val MICROSOFT = listOf(
    Field("mx", "MX address", "example-com.mail.protection.outlook.com", "Microsoft 365 admin center: Settings, Domains, your domain, DNS records."),
    Field("dkim1", "DKIM address for selector1 (optional)", "selector1-example-com._domainkey...", "Microsoft Defender portal: Email authentication settings, DKIM."),
    Field("dkim2", "DKIM address for selector2 (optional)", "selector2-example-com._domainkey..."),
    Field("verification", "Verification code (optional)", "MS=ms12345678", "Only needed if Microsoft is still asking you to prove you own the domain."),
)

/** Asks what a ready-made email setup needs. The answer is the changes to review; nothing has changed yet. */
@Composable
fun EmailDialog(app: AppModel, session: Session, zone: Zone, answer: (JsonElement?) -> Unit) {
    var service by remember { mutableIntStateOf(0) }
    val fields = if (service == 0) GOOGLE else MICROSOFT
    val values = remember(service) { fields.associate { it.name to TextFieldState() } }
    var problem by remember(service) { mutableStateOf<String?>(null) }
    var working by remember { mutableStateOf(false) }

    fun review() {
        working = true
        problem = null
        app.scope.launch {
            try {
                answer(session.ask("email_setup", "zone_id" to zone.id, "provider" to if (service == 0) "google" else "microsoft", "values" to json(*values.map { (name, box) -> name to box.text.toString() }.toTypedArray())))
            } catch (e: Exception) {
                problem = e.words()
                if (e !is CoreException) ErrorLog.write("email setup", e)
            }
            working = false
        }
    }

    ContentDialog(session.account, "Set up email", "Review changes", ::review, !working, onClose = { if (!working) answer(null) }) {
        problem?.let { InfoBar(Severity.ERROR, it) }
        Quiet("Adds the records that let your email service handle mail for ${zone.name}. You'll see every change before anything happens.")
        ComboBox(listOf("Google Workspace", "Microsoft 365"), service, { service = it }, header = "Email service")
        for (field in fields) {
            TextBox(values.getValue(field.name), header = field.header, example = field.example, lines = 5, options = PLAIN)
            if (field.where.isNotEmpty()) Quiet(field.where, Modifier.padding(bottom = 4.dp))
        }
    }
}

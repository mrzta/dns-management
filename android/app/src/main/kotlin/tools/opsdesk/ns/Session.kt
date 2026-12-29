package tools.opsdesk.ns

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonElement
import java.io.File

/** A domain and what is known about it. Screens update by themselves when it changes. */
class Zone(json: JsonElement) {
    val id = json.text("id")!!
    val name = json.text("name")!!
    /** The name as DNS stores it, which differs for names such as zürich.example. */
    val dnsName = json.text("dns_name")!!
    var info by mutableStateOf(json)
    var records by mutableStateOf(emptyList<JsonElement>())
    var issues by mutableStateOf(emptyList<JsonElement>())
    /** Changes made outside this app that nobody has confirmed yet. */
    var outside by mutableStateOf(emptyList<JsonElement>())
    var dnssec by mutableStateOf<JsonElement?>(null)
    var loaded by mutableStateOf(false)
    var error by mutableStateOf<String?>(null)
    var hasLocalCopy by mutableStateOf(true)

    val outsideCount get() = outside.sumOf { it.at("before").number("count") ?: 0 }.toInt()
    val accountId get() = info.at("account").text("id").orEmpty()
    val accountName get() = info.at("account").text("name") ?: accountId
    val canEdit get() = info.bool("can_edit") ?: false
    val warnings get() = issues.count { it.text("level") == "warning" }
    /** Things to look at. */
    val attention get() = warnings + outsideCount
}

/** One connected key (or the sample account) and everything loaded with it. */
class Session private constructor(private val id: Long, private val mode: Mode, account: Account?, private val folder: File, overview: JsonElement) {
    enum class Mode { LIVE, SAMPLE, OFFLINE }

    /** The saved account this belongs to. None for the sample account. */
    var account by mutableStateOf(account)
    /** Whether the key was saved, so it is there next time. */
    var keySaved = true

    val key = overview.at("key")
    val zones = overview.list("zones").map(::Zone)
    val isSample get() = mode == Mode.SAMPLE && account == null
    val isOffline get() = mode == Mode.OFFLINE
    /** What the title bar says next to the app's name. */
    val label get() = if (isSample) "Sample data" else if (isOffline) "Offline copy, view only" else account?.label.orEmpty()

    /** What Cloudflare calls the account behind this key. */
    val cloudflareName: String
        get() {
            val names = zones.map { it.accountName }.filter { it.isNotEmpty() }.distinct()
            return when (names.size) { 0 -> "Cloudflare account"; 1 -> names[0]; else -> "${names[0]} and ${names.size - 1} more" }
        }

    suspend fun ask(op: String, vararg args: Pair<String, Any?>): JsonElement = withContext(Dispatchers.IO) { Core.ask(id, op, *args) }

    suspend fun close() {
        ask("close")
    }

    suspend fun load(zone: Zone) {
        try {
            zone.fill(ask("zone", "zone_id" to zone.id))
        } catch (e: CoreException) {
            zone.error = e.message
        }
    }

    private fun Zone.fill(data: JsonElement) {
        info = data.at("zone")!!
        records = data.list("records")
        issues = data.list("issues")
        outside = data.list("outside")
        dnssec = data.at("dnssec")
        hasLocalCopy = data.bool("local_copy") ?: true
        error = null
        loaded = true
    }

    /** Looks for changes in the background. A failure is left for the next time. */
    private suspend fun check(zone: Zone) {
        try {
            zone.fill(ask("zone", "zone_id" to zone.id))
        } catch (_: CoreException) {
        }
    }

    suspend fun checkAll() = forEach { if (it.loaded) check(it) else load(it) }

    private suspend fun forEach(work: suspend (Zone) -> Unit) = coroutineScope {
        val gate = Semaphore(4)
        for (zone in zones.take(LOAD_AT_ONCE)) launch { gate.withPermit { work(zone) } }
    }

    /** @param wanted Checked between domains, to stop when this account is no longer shown. */
    suspend fun loadAll(wanted: () -> Boolean = { true }) {
        forEach { if (!it.loaded && wanted()) load(it) }
        for (zone in zones.drop(LOAD_AT_ONCE)) {
            delay(1000)
            if (!wanted()) return
            if (!zone.loaded) load(zone)
        }
    }

    /** Deletes this account's copies and history, and nothing of other accounts. */
    suspend fun deleteLocalData(): Boolean = withContext(Dispatchers.IO) {
        File(folder, "copies").deleteRecursively() && File(folder, "history.dat").let { !it.exists() || it.delete() }
    }

    companion object {
        private const val LOAD_AT_ONCE = 100 // the rest load slowly, to stay well inside Cloudflare's rate limit

        private suspend fun open(mode: Mode, account: Account?, folder: File, vararg args: Pair<String, Any?>): Session {
            // Always finishes, so that whoever asked can close it again.
            val reply = withContext(NonCancellable + Dispatchers.IO) { Core.ask(0, "open", "data_dir" to folder.path, *args) }
            return Session(reply.number("session")!!, mode, account, folder, reply.at("overview")!!)
        }

        /** Every operation Cloudflare documents. Loaded once, when first needed. */
        suspend fun catalog(): List<JsonElement> = catalog ?: withContext(Dispatchers.IO) { Core.ask(0, "catalog").items() }.also { catalog = it }
        private var catalog: List<JsonElement>? = null

        suspend fun live(account: Account, folder: File): Session =
            // Lets the automated tests add accounts without a real key.
            if (BuildConfig.PRETEND_ACCOUNTS && account.key.startsWith("sample-")) open(Mode.SAMPLE, account, folder, "mode" to "sample")
            else open(Mode.LIVE, account, folder, "key" to account.key, "email" to account.email)

        suspend fun offline(account: Account, folder: File) = open(Mode.OFFLINE, account, folder, "mode" to "offline")

        suspend fun sample(folder: File): Session {
            withContext(Dispatchers.IO) { folder.deleteRecursively() }
            return open(Mode.SAMPLE, null, folder, "mode" to "sample")
        }

        fun hasOfflineCopy(folder: File) = File(folder, "copies/overview.dat").exists()
    }
}

/** What to tell the person about a problem. */
fun Exception.words(): String {
    if (this is CancellationException) throw this
    return if (this is CoreException) message.orEmpty() else "Something went wrong. ($message)"
}

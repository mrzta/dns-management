package tools.opsdesk.ns

import android.app.Application
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import tools.opsdesk.ns.ui.AccountColours
import tools.opsdesk.ns.ui.AccountsPage
import tools.opsdesk.ns.ui.Dialogs
import tools.opsdesk.ns.ui.Page
import tools.opsdesk.ns.ui.StartPage
import tools.opsdesk.ns.ui.ZonePage
import java.io.File
import java.util.UUID

/** What is open: the account, the page, and the way back. */
class AppModel(app: Application) : AndroidViewModel(app) {
    val scope: CoroutineScope get() = viewModelScope
    val dialogs = Dialogs()
    lateinit var vault: Vault
        private set

    var session by mutableStateOf<Session?>(null)
        private set

    /** Shown instead of the pages while there is no account, or when adding or switching. */
    var start by mutableStateOf<StartPage?>(null)
        private set

    /** The open page last, and before it the ones to go back to. */
    val pages = mutableStateListOf<Page>()
    val page get() = pages.lastOrNull()
    var menuOpen by mutableStateOf(false)
    private var checked = 0L

    init {
        val first = StartPage(this)
        start = first
        scope.launch {
            withContext(Dispatchers.IO) {
                vault = Vault(app)
                Core.ask(0, "unlock", "secret" to vault.dataKey)
                File(app.filesDir, "accounts").listFiles { it.name.startsWith("new-") }?.forEach { it.deleteRecursively() } // left behind if the app was stopped
            }
            first.begin()
        }
    }

    // ---- Pages -----------------------------------------------------------------

    fun go(page: Page) {
        menuOpen = false
        pages.remove(page)
        pages += page
        if (pages.size > 20) pages.removeAt(0)
    }

    fun open(zone: Zone, filter: String = "") = go(pages.filterIsInstance<ZonePage>().find { it.zone === zone }?.also { if (filter.isNotEmpty()) it.find(filter) } ?: ZonePage(this, zone, filter))

    fun back() {
        if (pages.size > 1) pages.removeAt(pages.lastIndex)
    }

    fun showStart(account: Account? = null, adding: Boolean = false, zoneName: String? = null) {
        menuOpen = false
        val page = StartPage(this, account, adding, zoneName)
        start = page
        scope.launch { page.begin() }
    }

    /** Goes back to the account that is still open. */
    fun cancelStart() {
        if (session != null) start = null
    }

    /** @param zoneName Open this domain instead of the first one. */
    private fun showApp(session: Session, zoneName: String?) {
        pages.clear()
        val zone = session.zones.find { it.name == zoneName } ?: session.zones.firstOrNull()
        pages += if (zone == null) AccountsPage(this) else ZonePage(this, zone)
        start = null
        checked = SystemClock.elapsedRealtime()
        scope.launch { session.loadAll { this@AppModel.session === session } }
    }

    // ---- Accounts ----------------------------------------------------------------

    fun folder(account: Account) = File(getApplication<Application>().filesDir, "accounts/${account.id}")

    /** Opens a saved account. The one that was open stays open if this fails. */
    suspend fun open(account: Account, zoneName: String? = null) = use(Session.live(account, folder(account)), zoneName)

    /** Shows the copies of this account saved on this device, view only. */
    suspend fun openOffline(account: Account) = use(Session.offline(account, folder(account)))

    suspend fun openSample() = use(Session.sample(File(getApplication<Application>().cacheDir, "sample")))

    /** Checks a new key, saves it and opens it. A key that is already saved is just opened. */
    suspend fun add(key: String, email: String?) {
        vault.accounts.find { it.key == key }?.let { return open(it) }
        // Which folder it gets depends on whose account it is, so look first.
        val staging = File(getApplication<Application>().filesDir, "accounts/new-${UUID.randomUUID()}")
        val first = Session.live(Account("", "", email, key, 0), staging)
        val id = Vault.idFor(first.zones.map { it.accountId }, key)
        val name = first.cloudflareName
        first.close()
        withContext(Dispatchers.IO) { staging.deleteRecursively() }
        // A new key for an account that is already here replaces the old key, and keeps the name and colour.
        val known = vault.accounts.find { it.id == id }
        var account = Account(id, known?.name ?: name, email, key, known?.colour ?: AccountColours.first(id))
        var saved = true
        try {
            account = withContext(Dispatchers.IO) { vault.save(account) }
        } catch (e: Exception) {
            ErrorLog.write("saving the key", e)
            saved = false
        }
        use(Session.live(account, folder(account)).also { it.keySaved = saved })
    }

    private suspend fun use(new: Session, zoneName: String? = null) {
        val before = session
        session = new
        showApp(new, zoneName)
        before?.close()
        val account = new.account ?: return
        if (new.keySaved) withContext(Dispatchers.IO) {
            try { vault.remember(account) } catch (e: Exception) { ErrorLog.write("remembering the account", e) } // only a convenience
        }
    }

    suspend fun rename(account: Account, name: String, colour: Int) {
        val renamed = withContext(Dispatchers.IO) { vault.save(account.with(name, colour)) }
        if (session?.account?.id == account.id) session?.account = renamed
    }

    suspend fun remove(account: Account) {
        withContext(Dispatchers.IO) { vault.remove(account) }
        if (session?.account?.id == account.id) leave()
    }

    /** Closes the account and starts again. */
    suspend fun leave() {
        session?.close()
        session = null
        pages.clear()
        showStart()
    }

    suspend fun readLicences(): List<String> = withContext(Dispatchers.IO) { getApplication<Application>().assets.open("licences.txt").bufferedReader().readLines() }

    /** Notices changes made elsewhere. Runs while the app is on screen. */
    suspend fun watch() {
        while (true) {
            delay((checked + CHECK_EVERY - SystemClock.elapsedRealtime()).coerceAtLeast(1000))
            if (SystemClock.elapsedRealtime() < checked + CHECK_EVERY) continue
            checked = SystemClock.elapsedRealtime()
            session?.takeUnless { it.isOffline }?.checkAll()
        }
    }

    private companion object {
        const val CHECK_EVERY = 15 * 60 * 1000L
    }
}

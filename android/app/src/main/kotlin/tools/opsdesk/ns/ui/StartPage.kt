package tools.opsdesk.ns.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import tools.opsdesk.ns.Account
import tools.opsdesk.ns.AppModel
import tools.opsdesk.ns.CoreException
import tools.opsdesk.ns.ErrorLog
import tools.opsdesk.ns.Session
import tools.opsdesk.ns.Vault
import tools.opsdesk.ns.words

/**
 * Asks for a key, or opens a saved account.
 * @param wanted Open this account instead of the last one used.
 * @param zoneName The domain to show once the account is open.
 */
class StartPage(private val app: AppModel, private val wanted: Account? = null, private val adding: Boolean = false, private val zoneName: String? = null) {
    private var account by mutableStateOf(wanted)
    private var loading by mutableStateOf(!adding)
    private var others by mutableStateOf(emptyList<Account>())
    private var problem by mutableStateOf<Pair<Severity, String>?>(null)
    private val key = TextFieldState()
    private val email = TextFieldState()
    private val typed get() = key.text.trim().toString()
    private var canRetry by mutableStateOf(false)
    private var canOffline by mutableStateOf(false)

    suspend fun begin() {
        if (adding) return
        if (app.vault.broken) problem = Severity.WARNING to "Android couldn't open your saved keys. Paste a key to continue."
        account = wanted ?: app.vault.last()
        others = app.vault.accounts.filter { it.id != account?.id }
        account?.let { connectSaved(it) } ?: run { loading = false }
    }

    private suspend fun connectSaved(account: Account) {
        this.account = account
        others = app.vault.accounts.filter { it.id != account.id }
        open(account) { app.open(account, zoneName) }
    }

    private suspend fun open(saved: Account? = null, work: suspend () -> Unit) {
        loading = true
        problem = null
        try {
            work()
        } catch (e: Exception) {
            val message = e.words()
            if (e !is CoreException) ErrorLog.write("connecting", e)
            problem = Severity.ERROR to if (saved != null) "${saved.label}: $message" else message
            canRetry = saved != null && (e as? CoreException)?.kind != "Auth"
            canOffline = saved != null && (e as? CoreException)?.kind == "Network" && Session.hasOfflineCopy(app.folder(saved))
        }
        loading = false
    }

    private fun connect() {
        val text = typed
        if (text.isEmpty()) return
        app.scope.launch { open { app.add(text, email.text.trim().toString().takeIf { Vault.needsEmail(text) }) } }
    }

    @Composable
    fun Show() {
        val web = links()
        val canCancel = app.session != null
        BackHandler(canCancel && !loading) { app.cancelStart() }
        if (loading) {
            Box(Modifier.fillMaxSize(), Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    ProgressRing(48.dp)
                    Words("Loading your domains...")
                }
            }
            return
        }
        Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            TitleBar("", null)
            Column(Modifier.widthIn(max = 508.dp).fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, top = 40.dp, bottom = 24.dp), Arrangement.spacedBy(16.dp)) {
                Heading(if (adding) "Add another account" else "Connect to Cloudflare", style = Type.large)
                Quiet("Paste your key once. Your domains and everything your key can reach will load by themselves.")
                problem?.let { (severity, text) -> InfoBar(severity, text) }
                val needsEmail = Vault.needsEmail(typed)
                TextBox(
                    key, header = "Cloudflare key", example = "Paste your API token here", password = true,
                    options = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Password, imeAction = if (needsEmail) ImeAction.Next else ImeAction.Go), onDone = if (needsEmail) null else ::connect,
                )
                if (needsEmail) TextBox(
                    email, header = "Cloudflare login email", example = "Needed for Global API Keys", options = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Go), onDone = ::connect,
                )
                val full = Modifier.fillMaxWidth()
                Button("Connect", full, accent = true, enabled = typed.isNotEmpty(), onClick = ::connect)
                account?.let { saved ->
                    if (canRetry) Button("Try again with my saved key", full) { app.scope.launch { connectSaved(saved) } }
                    if (canOffline) Button("Open the copy on this device (view only)", full) { app.scope.launch { open(saved) { app.openOffline(saved) } } }
                }
                if (canCancel) Button("Cancel", full) { app.cancelStart() }
                for (other in others) Button("Open ${other.label}", full) { app.scope.launch { connectSaved(other) } }
                CardSurface {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Words("Don't have a key?", style = Type.strong)
                        Quiet("On Cloudflare, choose Create Token, pick the \"Edit zone DNS\" template, select your domains, and copy the key it shows you.")
                        Hyperlink("Create a key on Cloudflare") { web(KEYS) }
                    }
                }
                Quiet("Your key is encrypted by Android on this device and sent only to Cloudflare.", style = Type.caption)
                Quiet("This is an independent app. It isn't made or endorsed by Cloudflare. Cloudflare is a trademark of Cloudflare, Inc.", style = Type.caption)
                if (!adding) Hyperlink("Just looking? Try with sample data") { app.scope.launch { open { app.openSample() } } }
            }
        }
    }
}

const val KEYS = "https://dash.cloudflare.com/profile/api-tokens"

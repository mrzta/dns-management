package tools.opsdesk.ns.ui

import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import tools.opsdesk.ns.Account
import tools.opsdesk.ns.AppModel
import tools.opsdesk.ns.ErrorLog
import tools.opsdesk.ns.R
import tools.opsdesk.ns.text
import tools.opsdesk.ns.words
import java.text.DateFormat
import java.time.OffsetDateTime
import java.util.Date

/** The saved accounts, the open key, and what is kept on this device. */
class AccountsPage(private val app: AppModel) : Page() {
    private val session = app.session!!
    private var accounts by mutableStateOf(app.vault.accounts)

    private fun start(doing: String, work: suspend () -> Unit) {
        app.scope.launch {
            try {
                work()
            } catch (e: Exception) {
                notice = Notice(e.words(), Severity.ERROR)
                ErrorLog.write(doing, e)
            }
            accounts = app.vault.accounts
        }
    }

    private fun rename(account: Account) = start("renaming an account") {
        val (name, colour) = app.dialogs.show<Pair<String, Int>> { answer -> NameDialog(account, answer) } ?: return@start
        app.rename(account, name, colour)
    }

    private fun remove(account: Account) = start("removing an account") {
        if (app.dialogs.confirm(
                account, "Remove ${account.label}?",
                "Your domains stay exactly as they are, and the key keeps working until you delete it on Cloudflare. The change history stays on this device, and comes back if you add the account again.", "Remove",
            )
        ) app.remove(account)
    }

    private fun deleteLocalData() = start("deleting local data") {
        if (!app.dialogs.confirm(
                session.account, "Delete local copies and history?",
                "You won't be able to undo earlier changes or restore older records. This can't be reversed. Your live domains aren't affected.", "Delete",
            )
        ) return@start
        notice = if (session.deleteLocalData()) Notice("Local copies and history deleted.") else Notice("Some files couldn't be deleted. Try again.", Severity.ERROR)
    }

    @Composable
    override fun Show() = Scrolling(gap = 8) {
        item { PageTitle("Accounts") }
        if (session.zones.isEmpty()) item {
            InfoBar(Severity.INFO, "Your key works, but it can't see any domains. If you haven't added a domain to Cloudflare yet, do that first. If you have, edit the key on Cloudflare and include your domains under Zone Resources.")
        }
        if (!session.isSample) {
            items(accounts, { it.id }) { account ->
                val open = account.id == session.account?.id
                Card(R.drawable.ic_fluent_person_24_regular, account.label, if (open) "Open now" else "Saved on this device", colourOf(account)) {
                    if (!open) Button("Switch to", accent = true, about = account.label) { app.showStart(account) }
                    Button("Rename", about = account.label) { rename(account) }
                    Button("Remove", about = account.label) { remove(account) }
                }
            }
            item { Card(R.drawable.ic_fluent_add_24_regular, "Use another Cloudflare account", "Each account keeps its own domains, history and copies.") { Button("Add account") { app.showStart(adding = true) } } }
            item { Heading(session.account?.label.orEmpty()) }
        }
        item {
            val (title, detail) = when {
                session.isSample -> "Sample data" to "Nothing here is real, and changes disappear when you close the app."
                session.isOffline -> "Offline copy" to "You're looking at the copy saved on this device. Reopen the app when you're online to make changes."
                session.key.text("type") == "global" -> "Global API Key" to "This key can do anything in your Cloudflare account. An API token limited to your domains is safer."
                else -> "API token" to expiry(session.key.text("expires_on"))
            }
            Card(R.drawable.ic_fluent_key_24_regular, title, detail)
        }
        item { Card(R.drawable.ic_fluent_globe_24_regular, count(session.zones.size, "domain"), "${session.zones.count { it.canEdit }} you can edit") }
        if (!session.keySaved) item { Card(R.drawable.ic_fluent_warning_24_regular, "Your key isn't saved", "Android couldn't save it, so you'll need to paste it again next time.") }
        if (session.isSample) item { Card(R.drawable.ic_fluent_power_24_regular, "Leave sample data", "Go back and connect your own account.") { Button("Leave") { app.scope.launch { app.leave() } } } }
        else item { Card(R.drawable.ic_fluent_folder_24_regular, "Local copies and history", "Kept only on this device, for this account, so you can undo and restore.") { Button("Delete", about = "Local copies and history") { deleteLocalData() } } }
        item { Card(R.drawable.ic_fluent_document_24_regular, "Licences", "The open source software in this app") { Button("Open", about = "Licences") { app.go(LicencesPage(app)) } } }
        item { Quiet("This app is independent and isn't made or endorsed by Cloudflare. Cloudflare is a trademark of Cloudflare, Inc. The app sends your key only to Cloudflare and collects no data.", style = Type.caption) }
    }

    private fun expiry(date: String?): String {
        val time = date?.let { runCatching { OffsetDateTime.parse(it).toInstant().toEpochMilli() }.getOrNull() } ?: return "Doesn't expire. You can set an end date on Cloudflare for extra safety."
        return "Expires ${DateFormat.getDateInstance(DateFormat.LONG).format(Date(time))}"
    }
}

@Composable
private fun NameDialog(account: Account, answer: (Pair<String, Int>?) -> Unit) {
    val name = rememberTextFieldState(account.label)
    var colour by remember { mutableIntStateOf(account.colour) }
    ContentDialog(account, "Name and colour", "Save", { answer(name.text.trim().toString() to colour) }, name.text.isNotBlank(), onClose = { answer(null) }) {
        TextBox(name, header = "Name", longest = 60)
        ComboBox(AccountColours.names, colour, { colour = it }, header = "Colour", dots = AccountColours.all)
    }
}

/** The licences of the open source software, line by line because the text is long. */
class LicencesPage(private val app: AppModel) : Page() {
    private var lines by mutableStateOf(emptyList<String>())

    @Composable
    override fun Show() {
        OnOpen { if (lines.isEmpty()) lines = app.readLicences() }
        Scrolling(gap = 0) {
            item { PageTitle("Licences") }
            items(lines) { Quiet(it, style = Type.caption) }
        }
    }
}

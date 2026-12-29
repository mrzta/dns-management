package tools.opsdesk.ns.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.CompletableDeferred
import tools.opsdesk.ns.Account

/** Shows one question at a time, as Windows does. A second one is ignored. */
class Dialogs {
    var shown by mutableStateOf<(@Composable () -> Unit)?>(null)
        private set

    /** Waits for the answer. Null when it was dismissed or another question is open. */
    suspend fun <T : Any> show(content: @Composable (answer: (T?) -> Unit) -> Unit): T? {
        if (shown != null) return null
        val answer = CompletableDeferred<T?>()
        shown = { content { answer.complete(it) } }
        try {
            return answer.await()
        } finally {
            shown = null
        }
    }

    /** @param account Named at the top of every question, so nobody changes the wrong one. */
    suspend fun tell(account: Account?, title: String, message: String) {
        show<Unit> { answer -> ContentDialog(account, title, close = "Close", onClose = { answer(null) }) { SelectionContainer { Quiet(message) } } }
    }

    /**
     * Asks before something risky. Cancel is always the highlighted button.
     * @param acknowledge Has to be ticked first.
     */
    suspend fun confirm(account: Account?, title: String, message: String, yes: String, acknowledge: String? = null): Boolean = show<Boolean> { answer ->
        var ticked by remember { mutableStateOf(acknowledge == null) }
        ContentDialog(account, title, yes, onPrimary = { answer(true) }, primaryEnabled = ticked, highlightClose = true, onClose = { answer(null) }) {
            Quiet(message)
            if (acknowledge != null) CheckBox(acknowledge, ticked) { ticked = it }
        }
    } ?: false
}

@Composable
fun ContentDialog(
    account: Account?, title: String, primary: String? = null, onPrimary: () -> Unit = { }, primaryEnabled: Boolean = true,
    secondary: String? = null, onSecondary: () -> Unit = { }, close: String = "Cancel", highlightClose: Boolean = false, onClose: () -> Unit, content: @Composable () -> Unit,
) = Dialog(onClose, DialogProperties(dismissOnClickOutside = false, usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
    Box(Modifier.fillMaxSize().safeDrawingPadding().imePadding().padding(16.dp), Alignment.Center) {
        Column(
            Modifier.widthIn(max = 548.dp).fillMaxWidth().shadow(16.dp, CardShape).clip(CardShape).background(colours.base).border(1.dp, Color(0x66757575), CardShape)
                .clickable(enabled = false) { }.semantics { paneTitle = if (account == null) title else "$title Account: ${account.label}" },
        ) {
            Column(Modifier.weight(1f, fill = false).fillMaxWidth().background(colours.dialog).verticalScroll(rememberScrollState()).padding(24.dp), Arrangement.spacedBy(12.dp)) {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    if (account != null) Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Dot(colourOf(account), size = 10.dp)
                        Quiet(account.label, maxLines = 1)
                    }
                    Heading(title)
                }
                content()
            }
            Box(Modifier.fillMaxWidth().background(colours.cardStroke).padding(top = 1.dp).clearAndSetSemantics { })
            val buttons = listOfNotNull(
                primary?.let { Triple(it, onPrimary, !highlightClose) }, secondary?.let { Triple(it, onSecondary, false) }, Triple(close, onClose, highlightClose),
            )
            val show = @Composable { (text, act, accent): Triple<String, () -> Unit, Boolean>, modifier: Modifier -> Button(text, modifier, accent, enabled = text != primary || primaryEnabled, onClick = act) }
            // Three do not fit next to each other on a phone.
            if (buttons.size > 2 && !LocalWide.current) Column(Modifier.padding(24.dp), Arrangement.spacedBy(8.dp)) { for (button in buttons) show(button, Modifier.fillMaxWidth()) }
            else Row(Modifier.padding(24.dp), Arrangement.spacedBy(8.dp)) {
                if (buttons.size == 1) Box(Modifier.weight(1f))
                for (button in buttons) show(button, Modifier.weight(1f))
            }
        }
    }
}

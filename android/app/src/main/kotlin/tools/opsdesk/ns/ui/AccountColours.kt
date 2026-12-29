package tools.opsdesk.ns.ui

import androidx.compose.ui.graphics.Color
import tools.opsdesk.ns.Account

/** A colour for each account, always shown together with its name, to avoid changing the wrong one. The same as in the Windows app. */
object AccountColours {
    private val palette = listOf(
        "Blue" to Color(0xFF0F6CBD), "Green" to Color(0xFF2E8B2E), "Purple" to Color(0xFF8E6BC8), "Orange" to Color(0xFFD9641A),
        "Teal" to Color(0xFF0B8A8E), "Pink" to Color(0xFFD0339A), "Red" to Color(0xFFD13438), "Grey" to Color(0xFF7A8A90),
    )
    val names = palette.map { it.first }
    val all = palette.map { it.second }

    /** Until the person chooses one, it follows from the id. */
    fun first(id: String) = id.take(4).toInt(16) % palette.size
}

fun colourOf(account: Account) = AccountColours.all[account.colour.coerceIn(AccountColours.all.indices)]

package tools.opsdesk.ns

import android.util.Log

/** Unexpected problems, for finding out what went wrong. Never holds keys or records. */
object ErrorLog {
    fun write(doing: String, e: Throwable) {
        Log.w("OpsDeskNS", "$doing: ${e::class.java.name}", e)
    }
}

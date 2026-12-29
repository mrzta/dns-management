package tools.opsdesk.ns.ui

import android.app.WallpaperManager
import android.content.Context
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleStartEffect

/** The colours of WinUI 3 (its Common_themeresources), which the Windows app gets from Windows. */
class Colours(
    val dark: Boolean,
    val base: Color, val layer: Color, val divider: Color,
    val card: Color, val cardStroke: Color,
    val control: Color, val controlPressed: Color, val controlDisabled: Color, val controlStroke: Color, val controlStrokeStrong: Color, val inputActive: Color,
    val strong: Color, val subtle: Color, val subtlePressed: Color,
    val text: Color, val secondary: Color, val tertiary: Color, val disabled: Color,
    val accent: Color, val accentPressed: Color, val onAccent: Color, val accentDisabled: Color, val onAccentDisabled: Color, val accentText: Color,
    val success: Color, val caution: Color, val critical: Color, val attention: Color,
    val successBack: Color, val cautionBack: Color, val criticalBack: Color, val attentionBack: Color,
    val flyout: Color, val flyoutStroke: Color, val dialog: Color, val smoke: Color,
)

private val Dark = Colours(
    dark = true,
    base = Color(0xFF202020), layer = Color(0x4C3A3A3A), divider = Color(0x15FFFFFF),
    card = Color(0x0DFFFFFF), cardStroke = Color(0x19000000),
    control = Color(0x0FFFFFFF), controlPressed = Color(0x08FFFFFF), controlDisabled = Color(0x0BFFFFFF), controlStroke = Color(0x12FFFFFF), controlStrokeStrong = Color(0x18FFFFFF), inputActive = Color(0xB31E1E1E),
    strong = Color(0x9AFFFFFF), subtle = Color(0x0FFFFFFF), subtlePressed = Color(0x0AFFFFFF),
    text = Color(0xFFFFFFFF), secondary = Color(0xC5FFFFFF), tertiary = Color(0x87FFFFFF), disabled = Color(0x5DFFFFFF),
    accent = Color(0xFF60CDFF), accentPressed = Color(0xCC60CDFF), onAccent = Color(0xFF000000), accentDisabled = Color(0x28FFFFFF), onAccentDisabled = Color(0x87FFFFFF), accentText = Color(0xFF99EBFF),
    success = Color(0xFF6CCB5F), caution = Color(0xFFFCE100), critical = Color(0xFFFF99A4), attention = Color(0xFF60CDFF),
    successBack = Color(0xFF393D1B), cautionBack = Color(0xFF433519), criticalBack = Color(0xFF442726), attentionBack = Color(0xFF2B2B2B),
    flyout = Color(0xFF2C2C2C), flyoutStroke = Color(0x33000000), dialog = Color(0xFF2B2B2B), smoke = Color(0x4D000000),
)

private val Light = Colours(
    dark = false,
    base = Color(0xFFF3F3F3), layer = Color(0x80FFFFFF), divider = Color(0x0F000000),
    card = Color(0xB3FFFFFF), cardStroke = Color(0x0F000000),
    control = Color(0xB3FFFFFF), controlPressed = Color(0x4DF9F9F9), controlDisabled = Color(0x4DF9F9F9), controlStroke = Color(0x0F000000), controlStrokeStrong = Color(0x29000000), inputActive = Color(0xFFFFFFFF),
    strong = Color(0x9C000000), subtle = Color(0x09000000), subtlePressed = Color(0x06000000),
    text = Color(0xE4000000), secondary = Color(0x9E000000), tertiary = Color(0x72000000), disabled = Color(0x5C000000),
    accent = Color(0xFF005FB8), accentPressed = Color(0xCC005FB8), onAccent = Color(0xFFFFFFFF), accentDisabled = Color(0x37000000), onAccentDisabled = Color(0xFFFFFFFF), accentText = Color(0xFF003E92),
    success = Color(0xFF0F7B0F), caution = Color(0xFF9D5D00), critical = Color(0xFFC42B1C), attention = Color(0xFF005FB8),
    successBack = Color(0xFFDFF6DD), cautionBack = Color(0xFFFFF4CE), criticalBack = Color(0xFFFDE7E9), attentionBack = Color(0xFFF6F6F6),
    flyout = Color(0xFFFCFCFC), flyoutStroke = Color(0x0F000000), dialog = Color(0xFFFFFFFF), smoke = Color(0x4D000000),
)

/** The text sizes of WinUI 3. */
object Type {
    val caption = TextStyle(fontSize = 12.sp, lineHeight = 16.sp)
    val body = TextStyle(fontSize = 14.sp, lineHeight = 20.sp)
    val strong = body.copy(fontWeight = FontWeight.SemiBold)
    val subtitle = TextStyle(fontSize = 20.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold)
    val title = TextStyle(fontSize = 28.sp, lineHeight = 36.sp, fontWeight = FontWeight.SemiBold)
    /** 40 in Windows, which breaks into two lines on a phone. */
    val large = TextStyle(fontSize = 32.sp, lineHeight = 40.sp, fontWeight = FontWeight.SemiBold)
}

val LocalColours = staticCompositionLocalOf { Dark }

/** Room for the layout of the Windows app: tables, and buttons to the right of the text. */
val LocalWide = staticCompositionLocalOf { false }

val colours: Colours
    @Composable get() = LocalColours.current

@Composable
fun FluentTheme(content: @Composable () -> Unit) {
    val colours = if (isSystemInDarkTheme()) Dark else Light
    CompositionLocalProvider(
        LocalColours provides colours,
        LocalTextSelectionColors provides TextSelectionColors(colours.accent, colours.accent.copy(alpha = 0.4f)),
        content = content,
    )
}

/** Windows' Mica: the background takes a little colour from the wallpaper, without hurting how well text reads. */
@Composable
fun mica(): Brush {
    val context = LocalContext.current
    val colours = colours
    var wallpaper by remember { mutableStateOf(emptyList<Color>()) }
    LifecycleStartEffect(context) {
        wallpaper = wallpaperColours(context)
        onStopOrDispose { }
    }
    return remember(wallpaper, colours) {
        val tints = wallpaper.map { lerp(colours.base, it.atBrightnessOf(colours), 0.55f) }
        if (tints.isEmpty()) Brush.linearGradient(listOf(colours.base, colours.base)) else Brush.linearGradient(listOf(lerp(colours.base, tints.first(), 0.5f)) + tints + tints.last())
    }
}

/** Android tells every app the main colours of the wallpaper, but not the picture itself. */
private fun wallpaperColours(context: Context): List<Color> = try {
    if (android.os.Build.VERSION.SDK_INT < 27) emptyList()
    else WallpaperManager.getInstance(context).getWallpaperColors(WallpaperManager.FLAG_SYSTEM)?.let { found ->
        listOfNotNull(found.primaryColor, found.secondaryColor, found.tertiaryColor).map { Color(it.toArgb()) }
    }.orEmpty()
} catch (_: RuntimeException) {
    emptyList() // some phones have no wallpaper service
}

private fun Color.atBrightnessOf(colours: Colours): Color {
    val hsv = FloatArray(3)
    android.graphics.Color.colorToHSV(toArgb(), hsv)
    return if (colours.dark) Color.hsv(hsv[0], hsv[1].coerceAtMost(0.7f), 0.2f) else Color.hsv(hsv[0], (hsv[1] * 0.12f).coerceAtMost(0.08f), 0.97f)
}

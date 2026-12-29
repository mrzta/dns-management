package tools.opsdesk.ns.ui

import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.BasicSecureTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldDecorator
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.foundation.text.input.maxLengthTrim
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import tools.opsdesk.ns.R

val ControlShape = RoundedCornerShape(4.dp)
val CardShape = RoundedCornerShape(8.dp)
private val ControlHeight = 40.dp // 32 in Windows, which is too small for a finger

// ---- Text ----------------------------------------------------------------------

@Composable
fun Words(
    text: String, modifier: Modifier = Modifier, style: TextStyle = Type.body, colour: Color = colours.text,
    maxLines: Int = Int.MAX_VALUE, align: TextAlign = TextAlign.Unspecified,
) = BasicText(text, modifier, style.copy(color = colour, textAlign = align), overflow = TextOverflow.Ellipsis, maxLines = maxLines)

/** Explanations and details, in the softer colour. */
@Composable
fun Quiet(text: String, modifier: Modifier = Modifier, style: TextStyle = Type.body, maxLines: Int = Int.MAX_VALUE) = Words(text, modifier, style, colours.secondary, maxLines)

@Composable
fun Heading(text: String, modifier: Modifier = Modifier, style: TextStyle = Type.subtitle, maxLines: Int = Int.MAX_VALUE) =
    Words(text, modifier.semantics { heading() }, style, maxLines = maxLines)

@Composable
fun Icon(@DrawableRes id: Int, modifier: Modifier = Modifier, size: Dp = 20.dp, colour: Color = colours.text) =
    Image(painterResource(id), null, modifier.size(size), colorFilter = ColorFilter.tint(colour))

// ---- Buttons -------------------------------------------------------------------

/** The outline Windows shows around the control the keyboard is on. */
@Composable
fun Modifier.focusOutline(source: MutableInteractionSource, shape: Shape = ControlShape): Modifier {
    val focused by source.collectIsFocusedAsState()
    return if (focused) border(2.dp, colours.text, shape) else this
}

/** A line around a control that is a little stronger at the bottom, as Windows draws it. */
@Composable
private fun Modifier.controlSurface(back: Color, bottom: Color = colours.controlStrokeStrong, bottomWidth: Dp = 1.dp): Modifier =
    clip(ControlShape).background(back).border(1.dp, colours.controlStroke, ControlShape).drawWithContent {
        drawContent()
        drawRect(bottom, Offset(0f, size.height - bottomWidth.toPx()), Size(size.width, bottomWidth.toPx()))
    }

/**
 * @param about What the button belongs to, for screen readers, when a page has several with the same text.
 * @param menu Shows that it opens a list.
 */
@Composable
fun Button(
    text: String, modifier: Modifier = Modifier, accent: Boolean = false, enabled: Boolean = true, about: String? = null,
    @DrawableRes icon: Int? = null, menu: Boolean = false, alignLeft: Boolean = false, onClick: () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val back = when {
        accent -> if (!enabled) colours.accentDisabled else if (pressed) colours.accentPressed else colours.accent
        else -> if (!enabled) colours.controlDisabled else if (pressed) colours.controlPressed else colours.control
    }
    val ink = when {
        accent -> if (enabled) colours.onAccent else colours.onAccentDisabled
        else -> if (!enabled) colours.disabled else if (pressed) colours.secondary else colours.text
    }
    Row(
        modifier.controlSurface(back).focusOutline(source)
            .clickable(source, null, enabled, role = if (menu) Role.DropdownList else Role.Button, onClick = onClick)
            .then(if (about == null) Modifier else Modifier.semantics(mergeDescendants = true) { contentDescription = "$text: $about" })
            .defaultMinSize(minHeight = ControlHeight).padding(horizontal = 12.dp, vertical = 8.dp),
        if (alignLeft) Arrangement.Start else Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        icon?.let { Icon(it, size = 16.dp, colour = ink) }
        Words(text, if (about == null) Modifier else Modifier.clearAndSetSemantics { }, colour = ink)
        if (menu) Icon(R.drawable.ic_fluent_chevron_down_24_regular, size = 12.dp, colour = ink)
    }
}

/** @param name What it does. Shown to nobody, but read out by screen readers. */
@Composable
fun IconButton(@DrawableRes icon: Int, name: String, modifier: Modifier = Modifier, filled: Boolean = false, accent: Boolean = false, enabled: Boolean = true, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val back = when {
        accent -> if (!enabled) colours.accentDisabled else if (pressed) colours.accentPressed else colours.accent
        filled -> if (!enabled) colours.controlDisabled else if (pressed) colours.controlPressed else colours.control
        else -> if (pressed) colours.subtle else Color.Transparent
    }
    Box(
        modifier.size(ControlHeight).then(if (filled || accent) Modifier.controlSurface(back) else Modifier.clip(ControlShape).background(back)).focusOutline(source)
            .clickable(source, null, enabled, role = Role.Button, onClick = onClick).semantics { contentDescription = name },
        Alignment.Center,
    ) {
        Icon(icon, size = if (filled || accent) 18.dp else 20.dp, colour = if (accent) (if (enabled) colours.onAccent else colours.onAccentDisabled) else if (enabled) colours.text else colours.disabled)
    }
}

@Composable
fun Hyperlink(text: String, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    Box(modifier.clip(ControlShape).focusOutline(source).clickable(source, null, role = Role.Button, onClick = onClick).defaultMinSize(minHeight = ControlHeight), Alignment.CenterStart) {
        Words(text, colour = if (pressed) colours.accentText.copy(alpha = 0.7f) else colours.accentText)
    }
}

// ---- Boxes to fill in -------------------------------------------------------------

@Composable
private fun Header(text: String, modifier: Modifier = Modifier) = Words(text, modifier.padding(bottom = 6.dp).clearAndSetSemantics { })

/** @param name For screen readers, when there is no header. */
@Composable
fun TextBox(
    text: TextFieldState, modifier: Modifier = Modifier, header: String? = null, name: String = header.orEmpty(), example: String = "",
    lines: Int = 1, password: Boolean = false, code: Boolean = false, readOnly: Boolean = false, longest: Int? = null,
    options: KeyboardOptions = KeyboardOptions.Default, onDone: (() -> Unit)? = null, tail: (@Composable () -> Unit)? = null,
) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    var revealed by remember { mutableStateOf(false) }
    val active = focused && !readOnly
    val style = (if (code) Type.caption.copy(fontFamily = FontFamily.Monospace) else Type.body).copy(color = colours.text)
    val field = Modifier.fillMaxWidth().semantics { contentDescription = name }
    val done = onDone?.let { KeyboardActionHandler { _ -> it() } }
    val box = TextFieldDecorator { inner ->
        Row(
            Modifier.controlSurface(if (active) colours.inputActive else colours.control, if (active) colours.accent else colours.strong, if (active) 2.dp else 1.dp)
                .defaultMinSize(minHeight = ControlHeight).padding(start = 11.dp, end = if (tail == null && !password) 11.dp else 0.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.weight(1f).padding(vertical = 8.dp)) {
                if (text.text.isEmpty()) Quiet(example, Modifier.clearAndSetSemantics { }, maxLines = lines.coerceAtMost(3))
                inner()
            }
            if (password && text.text.isNotEmpty()) IconButton(if (revealed) R.drawable.ic_fluent_eye_off_24_regular else R.drawable.ic_fluent_eye_24_regular, if (revealed) "Hide" else "Show") { revealed = !revealed }
            tail?.invoke()
        }
    }
    Column(modifier) {
        header?.let { Header(it) }
        if (password) BasicSecureTextField(
            text, field, textStyle = style, keyboardOptions = options, onKeyboardAction = done, interactionSource = source, cursorBrush = SolidColor(colours.text), decorator = box,
            textObfuscationMode = if (revealed) TextObfuscationMode.Visible else TextObfuscationMode.RevealLastTyped,
        ) else BasicTextField(
            text, field, readOnly = readOnly, inputTransformation = longest?.let { InputTransformation.maxLengthTrim(it) }, textStyle = style, keyboardOptions = options, onKeyboardAction = done,
            lineLimits = if (lines == 1) TextFieldLineLimits.SingleLine else TextFieldLineLimits.MultiLine(maxHeightInLines = lines), interactionSource = source, cursorBrush = SolidColor(colours.text), decorator = box,
        )
    }
}

/** Puts a list right below what opened it, or above when there is no room. */
private class NextTo(private val gap: Int) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val below = anchorBounds.bottom + gap
        val y = if (below + popupContentSize.height <= windowSize.height) below else (anchorBounds.top - gap - popupContentSize.height).coerceAtLeast(0)
        return IntOffset(anchorBounds.left.coerceIn(0, (windowSize.width - popupContentSize.width).coerceAtLeast(0)), y)
    }
}

@Composable
private fun Flyout(onClose: () -> Unit, width: Dp, content: @Composable () -> Unit) {
    val gap = with(LocalDensity.current) { 4.dp.roundToPx() }
    Popup(remember { NextTo(gap) }, onClose, PopupProperties(focusable = true)) {
        Column(
            Modifier.width(width).heightIn(max = 400.dp).shadow(8.dp, CardShape).clip(CardShape).background(colours.flyout).border(1.dp, colours.flyoutStroke, CardShape)
                .verticalScroll(rememberScrollState()).padding(vertical = 4.dp),
        ) { content() }
    }
}

@Composable
private fun FlyoutItem(text: String, selected: Boolean?, dot: Color? = null, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val click = if (selected == null) Modifier.clickable(source, null, role = Role.Button, onClick = onClick) else Modifier.selectable(selected, source, null, role = Role.RadioButton, onClick = onClick)
    Row(
        Modifier.padding(horizontal = 4.dp, vertical = 2.dp).fillMaxWidth().clip(ControlShape).background(if (selected == true || pressed) colours.subtle else Color.Transparent).focusOutline(source)
            .then(click).defaultMinSize(minHeight = 44.dp).padding(end = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Pill(selected == true)
        Spacer(Modifier.width(9.dp))
        dot?.let { Dot(it, Modifier.padding(end = 10.dp)) }
        Words(text, maxLines = 2)
    }
}

/** The short accent line that marks what is selected. */
@Composable
fun Pill(shown: Boolean) {
    val height by animateDpAsState(if (shown) 16.dp else 0.dp, tween(150))
    Box(Modifier.width(3.dp), Alignment.Center) { Box(Modifier.size(3.dp, height).clip(CircleShape).background(colours.accent)) }
}

@Composable
fun Dot(colour: Color, modifier: Modifier = Modifier, size: Dp = 12.dp) = Box(modifier.size(size).clip(CircleShape).background(colour))

/** @param dots A colour in front of each choice. */
@Composable
fun ComboBox(
    choices: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier, header: String? = null, name: String = header.orEmpty(), enabled: Boolean = true, dots: List<Color>? = null,
) {
    var open by remember { mutableStateOf(false) }
    var width by remember { mutableStateOf(0.dp) }
    val density = LocalDensity.current
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val shown = choices.getOrElse(selected) { "" }
    Column(modifier) {
        header?.let { Header(it) }
        Row(
            Modifier.fillMaxWidth().onSizeChanged { width = with(density) { it.width.toDp() } }
                .controlSurface(if (!enabled) colours.controlDisabled else if (pressed) colours.controlPressed else colours.control).focusOutline(source)
                .clickable(source, null, enabled, role = Role.DropdownList) { open = true }
                .semantics(mergeDescendants = true) { contentDescription = name; stateDescription = shown }
                .defaultMinSize(minHeight = ControlHeight).padding(start = 12.dp, end = 12.dp),
            Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
        ) {
            dots?.getOrNull(selected)?.let { Dot(it) }
            Words(shown, Modifier.weight(1f).clearAndSetSemantics { }, colour = if (enabled) colours.text else colours.disabled, maxLines = 1)
            Icon(R.drawable.ic_fluent_chevron_down_24_regular, size = 12.dp, colour = if (enabled) colours.secondary else colours.disabled)
        }
        if (open) Flyout({ open = false }, width) {
            choices.forEachIndexed { at, choice -> FlyoutItem(choice, at == selected, dots?.getOrNull(at)) { open = false; onSelect(at) } }
        }
    }
}

/** A button that opens a list of things to do. */
@Composable
fun MenuButton(text: String, choices: List<String>, enabled: Boolean = true, onSelect: (Int) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        Button(text, enabled = enabled, menu = true) { open = true }
        if (open) Flyout({ open = false }, 160.dp) { choices.forEachIndexed { at, choice -> FlyoutItem(choice, null) { open = false; onSelect(at) } } }
    }
}

@Composable
fun ToggleSwitch(header: String, on: Boolean, onChange: (Boolean) -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true, onText: String = "On", offText: String = "Off") {
    val source = remember { MutableInteractionSource() }
    val at by animateDpAsState(if (on) 23.dp else 3.dp, tween(120))
    Column(
        modifier.fillMaxWidth().clip(ControlShape).focusOutline(source).toggleable(on, source, null, enabled, Role.Switch, onChange),
    ) {
        Words(header, Modifier.padding(bottom = 6.dp))
        Row(Modifier.defaultMinSize(minHeight = 32.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            val track = if (on) (if (enabled) colours.accent else colours.accentDisabled) else Color.Transparent
            Box(Modifier.size(40.dp, 20.dp).clip(CircleShape).background(track).then(if (on) Modifier else Modifier.border(1.dp, if (enabled) colours.strong else colours.disabled, CircleShape)), Alignment.CenterStart) {
                Box(Modifier.offset { IntOffset(at.roundToPx(), 0) }.size(14.dp).clip(CircleShape).background(if (on) (if (enabled) colours.onAccent else colours.onAccentDisabled) else if (enabled) colours.secondary else colours.disabled))
            }
            Words(if (on) onText else offText, colour = if (enabled) colours.text else colours.disabled)
        }
    }
}

/** Only the square. What it means is next to it, in the same tappable area. */
@Composable
fun CheckMark(on: Boolean) = Box(
    Modifier.size(20.dp).clip(ControlShape).background(if (on) colours.accent else colours.control).then(if (on) Modifier else Modifier.border(1.dp, colours.strong, ControlShape)), Alignment.Center,
) { if (on) Icon(R.drawable.ic_fluent_checkmark_16_filled, size = 14.dp, colour = colours.onAccent) }

@Composable
fun CheckBox(text: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val source = remember { MutableInteractionSource() }
    Row(Modifier.fillMaxWidth().clip(ControlShape).focusOutline(source).toggleable(on, source, null, role = Role.Checkbox, onValueChange = onChange).padding(vertical = 6.dp), Arrangement.spacedBy(10.dp)) {
        CheckMark(on)
        Words(text, Modifier.weight(1f))
    }
}

// ---- Messages and cards -------------------------------------------------------------

enum class Severity { INFO, SUCCESS, WARNING, ERROR }

/** A message bar. Screen readers read it out when it appears. */
@Composable
fun InfoBar(severity: Severity, message: String, modifier: Modifier = Modifier, onClose: (() -> Unit)? = null, action: (@Composable () -> Unit)? = null) {
    val (back, ink, icon) = when (severity) {
        Severity.INFO -> Triple(colours.attentionBack, colours.attention, R.drawable.ic_fluent_info_24_filled)
        Severity.SUCCESS -> Triple(colours.successBack, colours.success, R.drawable.ic_fluent_checkmark_circle_24_filled)
        Severity.WARNING -> Triple(colours.cautionBack, colours.caution, R.drawable.ic_fluent_error_circle_24_filled)
        Severity.ERROR -> Triple(colours.criticalBack, colours.critical, R.drawable.ic_fluent_dismiss_circle_24_filled)
    }
    Row(modifier.fillMaxWidth().clip(ControlShape).background(back).border(1.dp, colours.cardStroke, ControlShape).padding(start = 14.dp), Arrangement.spacedBy(12.dp)) {
        Icon(icon, Modifier.padding(top = 14.dp), 18.dp, ink)
        FlowRow(Modifier.weight(1f).padding(vertical = 5.dp), Arrangement.spacedBy(16.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            Words(message, Modifier.padding(vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite })
            action?.invoke()
        }
        if (onClose != null) IconButton(R.drawable.ic_fluent_dismiss_24_regular, "Close", Modifier.padding(top = 4.dp, end = 4.dp), onClick = onClose) else Spacer(Modifier.width(2.dp))
    }
}

@Composable
fun CardSurface(modifier: Modifier = Modifier, content: @Composable () -> Unit) =
    Box(modifier.fillMaxWidth().clip(CardShape).background(colours.card).border(1.dp, colours.cardStroke, CardShape).padding(16.dp)) { content() }

/** A card with an icon, a title, an explanation and optional buttons: on the right, or below on a phone. */
@Composable
fun Card(@DrawableRes icon: Int, title: String, detail: String = "", dot: Color? = null, actions: (@Composable () -> Unit)? = null) = CardSurface {
    val wide = LocalWide.current
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), if (wide) Alignment.CenterVertically else Alignment.Top) {
        if (dot == null) Icon(icon) else Dot(dot, Modifier.padding(4.dp))
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Words(title, style = Type.strong)
            if (detail.isNotEmpty()) Quiet(detail)
            if (!wide && actions != null) FlowRow(Modifier.padding(top = 8.dp), Arrangement.spacedBy(8.dp), Arrangement.spacedBy(8.dp)) { actions() }
        }
        if (wide && actions != null) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { actions() }
    }
}

@Composable
fun Expander(title: String, content: @Composable () -> Unit) {
    var open by rememberSaveable { mutableStateOf(false) }
    val source = remember { MutableInteractionSource() }
    Column(Modifier.fillMaxWidth().clip(ControlShape).background(colours.card).border(1.dp, colours.cardStroke, ControlShape)) {
        Row(
            Modifier.fillMaxWidth().focusOutline(source).clickable(source, null, role = Role.Button) { open = !open }
                .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }.defaultMinSize(minHeight = 48.dp).padding(horizontal = 16.dp),
            Arrangement.SpaceBetween, Alignment.CenterVertically,
        ) {
            Words(title, Modifier.weight(1f))
            Icon(R.drawable.ic_fluent_chevron_down_24_regular, Modifier.rotate(if (open) 180f else 0f), 16.dp, colours.secondary)
        }
        AnimatedVisibility(open) {
            Column {
                Box(Modifier.fillMaxWidth().height(1.dp).background(colours.divider))
                Box(Modifier.padding(16.dp)) { content() }
            }
        }
    }
}

/** The tabs at the top of a domain. */
@Composable
fun SelectorBar(names: List<String>, selected: Int, onSelect: (Int) -> Unit) = Row(Modifier.horizontalScroll(rememberScrollState()).selectableGroup()) {
    names.forEachIndexed { at, name ->
        val source = remember { MutableInteractionSource() }
        val width by animateDpAsState(if (at == selected) 16.dp else 0.dp, tween(150))
        Column(
            Modifier.clip(ControlShape).focusOutline(source).selectable(at == selected, source, null, role = Role.Tab) { onSelect(at) }.defaultMinSize(minHeight = 44.dp).padding(horizontal = 12.dp),
            Arrangement.Center, Alignment.CenterHorizontally,
        ) {
            Words(name, Modifier.padding(top = 4.dp, bottom = 5.dp))
            Box(Modifier.size(width, 3.dp).clip(CircleShape).background(colours.accent))
        }
    }
}

@Composable
fun ProgressRing(size: Dp = 20.dp) {
    val turn by rememberInfiniteTransition().animateFloat(0f, 360f, infiniteRepeatable(tween(1100, easing = LinearEasing)))
    val colour = colours.accent
    Canvas(Modifier.size(size).semantics { progressBarRangeInfo = ProgressBarRangeInfo.Indeterminate; contentDescription = "Loading" }) {
        val width = this.size.minDimension / 8
        drawArc(colour, turn, 110f, false, Offset(width / 2, width / 2), Size(this.size.width - width, this.size.height - width), style = Stroke(width, cap = StrokeCap.Round))
    }
}

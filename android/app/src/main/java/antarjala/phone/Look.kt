package antarjala.phone

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.InsetDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.roundToInt

/** The desktop's greys (src/view.rs, `pal`), as the iPhone has them (ios/Look.swift): 24 to see and 48 to touch. */
object Look {
    var dark = false
    /** Settings' text size: the app's words this much larger (the phone's own size comes on top). */
    var scale = 1f
    /** Fewer distractions: the app keeps still. */
    var calm = false
    /** Settings' text sizes, as the iPhone's: the app's words, and how much larger pages are drawn. */
    val sizes = mapOf("large" to 1.15f, "larger" to 1.35f, "largest" to 1.6f)
    /** How long something moves: not at all while the app keeps still, or the phone's motion is off. */
    fun moving(ms: Long) = if (calm || !android.animation.ValueAnimator.areAnimatorsEnabled()) 0L else ms
    /** Jñānadvāra: laid out around its door, in the lamp's green and cream (icons/jnanadvara-full.svg). Antarjāla: greys. */
    const val door = BuildConfig.DOOR
    private fun tone(light: Int, night: Int, doorLight: Int, doorNight: Int): Int {
        val it = if (door) (if (dark) doorNight else doorLight) else (if (dark) night else light) * 0x010101
        return 0xff shl 24 or it
    }
    val ground get() = tone(0xff, 0x1c, 0xfbf8f1, 0x122a2e)
    val ink get() = tone(0x17, 0xed, 0x10312a, 0xe8efed)
    val wash get() = tone(0xe7, 0x2d, 0xe9dfca, 0x254a50)
    val frame get() = tone(0xf4, 0x13, 0xf3ebd9, 0x0e1f22)
    val card get() = tone(0xf6, 0x26, 0xf6f0e3, 0x173438)
    val line get() = tone(0xe8, 0x33, 0xded2b8, 0x35585d)
    val quiet get() = tone(0x5c, 0xa6, 0x4c5f58, 0xa3b8b5)
    /** The door in the middle of the row, and what stands on it: cream by night, green by day. */
    val leaf get() = if (dark) CREAM else GREEN
    val onLeaf get() = if (dark) GREEN else CREAM
    val CREAM = 0xfff3e5c8.toInt()
    val GREEN = 0xff0f3d33.toInt()
    val alarm get() = if (dark) 0xffff6b60.toInt() else 0xffb3261e.toInt()

    /** The letter chips' colours, from the palette: tide, seaweed, lagoon, rust, moss, amber. */
    val chips = intArrayOf(0xff16697a.toInt(), 0xff254a50.toInt(), 0xff7799a5.toInt(), 0xffb4531b.toInt(), 0xff2f6f4f.toInt(), 0xff8a4b08.toInt())

    fun Context.dp(n: Number) = (n.toFloat() * resources.displayMetrics.density).roundToInt()

    fun round(c: Context, colour: Int, corner: Number, stroke: Int = 0, strokeWidth: Number = 1) = GradientDrawable().apply {
        cornerRadius = c.dp(corner).toFloat()
        setColor(colour)
        if (stroke != 0) setStroke(c.dp(strokeWidth), stroke)
    }

    /** What a press looks like on anything that can be pressed. */
    fun pressable(c: Context, resting: Int, corner: Number = 0) =
        RippleDrawable(ColorStateList.valueOf(wash), round(c, resting, corner), round(c, -1, corner))

    fun text(c: Context, words: String, size: Float = 16f, colour: Int = ink, weight: Int = 400, lines: Int = 0) = TextView(c).apply {
        text = words
        setTextSize(TypedValue.COMPLEX_UNIT_SP, size * scale)
        setTextColor(colour)
        typeface = Typeface.create(Typeface.DEFAULT, weight, false)
        if (lines > 0) { maxLines = lines; ellipsize = TextUtils.TruncateAt.END }
    }

    fun icon(c: Context, drawable: Int, colour: Int = ink, size: Int = 24) = ImageView(c).apply {
        setImageResource(drawable)
        imageTintList = ColorStateList.valueOf(colour)
        layoutParams = LinearLayout.LayoutParams(c.dp(size), c.dp(size))
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    /** The shape of a door: an arch above, small corners below. */
    fun arch(c: Context, colour: Int, wide: Number, foot: Number = 6) = GradientDrawable().apply {
        val (a, b) = c.dp(wide) / 2f to c.dp(foot).toFloat()
        cornerRadii = floatArrayOf(a, a, a, a, b, b, b, b)
        setColor(colour)
    }

    /** The door as a button: 38 by 42 to see, 48 to touch. */
    fun leaf(c: Context, picture: Int, word: String, act: () -> Unit) = ImageButton(c).apply {
        setImageResource(picture)
        contentDescription = word
        setOnClickListener { act() }
        dressLeaf(this)
    }

    fun dressLeaf(b: ImageButton) = with(b.context) {
        b.imageTintList = ColorStateList.valueOf(onLeaf)
        b.background = InsetDrawable(RippleDrawable(ColorStateList.valueOf(wash), arch(this, leaf, 38), null), dp(5), dp(3), dp(5), dp(3))
    }

    /** A site's letter on its colour, as the tab rows and tiles have it. */
    fun chip(c: Context, letter: String, seed: String, size: Int = 24) = TextView(c).apply {
        text = letter
        gravity = Gravity.CENTER
        setTextColor(-1)
        setTextSize(TypedValue.COMPLEX_UNIT_PX, c.dp(size) * 0.46f)
        typeface = Typeface.create(Typeface.DEFAULT, 700, false)
        background = round(c, chips[Math.floorMod(seed.hashCode(), chips.size)], size / 4f)
        layoutParams = LinearLayout.LayoutParams(c.dp(size), c.dp(size))
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
    }
}

/** A switch as drawn: it only shows; the row it is in is what one presses. 40 by 24, as the boards have it. */
class Switch(c: Context, on: Boolean) : FrameLayout(c) {
    private val knob = View(c)
    var on = on
        set(v) { field = v; paint() }

    init {
        with(Look) {
            addView(knob, LayoutParams(c.dp(16), c.dp(16), Gravity.CENTER_VERTICAL))
            knob.background = round(c, ground, 8)
            layoutParams = LinearLayout.LayoutParams(c.dp(40), c.dp(24))
        }
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        paint()
    }

    private fun paint() = with(Look) {
        background = round(context, if (on) ink else grey(), 12)
        val end = on != (layoutDirection == LAYOUT_DIRECTION_RTL)
        (knob.layoutParams as LayoutParams).marginStart = context.dp(if (end) 20 else 4)
        (knob.layoutParams as LayoutParams).gravity = Gravity.CENTER_VERTICAL or Gravity.START
        knob.requestLayout()
    }

    private fun grey() = if (Look.dark) 0xff8a8a8a.toInt() else 0xff5c5c5c.toInt()
}

/** One line of a menu or a list of settings: 56 high, more when the text needs it. */
class Row(
    c: Context, lead: Int?, val title: String, note: String? = null, end: End = End.None,
    destructive: Boolean = false, act: (Row) -> Unit,
) : LinearLayout(c) {
    sealed class End {
        object None : End()
        object Chevron : End()
        class On(val on: Boolean) : End()
        class Check(val on: Boolean) : End()
        class Words(val text: String) : End()
    }

    var toggle: Switch? = null
        private set
    var checked = false
        private set

    init {
        with(Look) {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = c.dp(56)
            setPadding(c.dp(16), c.dp(8), c.dp(16), c.dp(8))
            background = pressable(c, 0)
            if (lead != null) addView(icon(c, lead), LayoutParams(c.dp(24), c.dp(24)).apply { marginEnd = c.dp(16) })
            val words = LinearLayout(c).apply { orientation = VERTICAL }
            // Lined up with the screen, not the script: an English name sits right in Urdu too.
            words.addView(text(c, title, 16f, if (destructive) alarm else ink).apply { textAlignment = TEXT_ALIGNMENT_VIEW_START })
            if (note != null) words.addView(text(c, note, 14f, quiet).apply { textAlignment = TEXT_ALIGNMENT_VIEW_START })
            addView(words, LayoutParams(0, WRAP_CONTENT, 1f))
            when (end) {
                End.None -> {}
                End.Chevron -> addView(icon(c, R.drawable.chev, quiet, 16), LayoutParams(c.dp(16), c.dp(16)).apply { marginStart = c.dp(16) })
                is End.On -> Switch(c, end.on).also { toggle = it; addView(it, LayoutParams(c.dp(40), c.dp(24)).apply { marginStart = c.dp(16) }) }
                is End.Check -> {
                    checked = end.on
                    addView(icon(c, R.drawable.check).apply { alpha = if (end.on) 1f else 0f }, LayoutParams(c.dp(24), c.dp(24)).apply { marginStart = c.dp(16) })
                }
                is End.Words -> addView(text(c, end.text, 14f, quiet), LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginStart = c.dp(16) })
            }
            contentDescription = listOfNotNull(title, note).joinToString(", ")
            when (end) {
                is End.On -> { isClickable = true; accessibilityDelegate = Toggles(end.on) }
                is End.Check -> isSelected = end.on
                else -> {}
            }
            setOnClickListener { act(this@Row) }
        }
    }

    /** Read as a switch, on or off. */
    private class Toggles(val on: Boolean) : AccessibilityDelegate() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: android.view.accessibility.AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.className = android.widget.Switch::class.java.name
            info.isCheckable = true
            info.isChecked = (host as Row).toggle?.on ?: on
        }
    }
}

/** Rows on a card of their own, as Settings and the boards have them: radius 16, a line between rows. */
fun card(c: Context, rows: List<View>): LinearLayout = with(Look) {
    LinearLayout(c).apply {
        orientation = LinearLayout.VERTICAL
        background = round(c, card, 16, line, 1)
        clipToOutline = true
        rows.forEachIndexed { i, row ->
            if (i > 0) addView(View(c).apply { setBackgroundColor(line) }, LinearLayout.LayoutParams(MATCH_PARENT, 1).apply { marginStart = c.dp(16) })
            addView(row, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
    }
}

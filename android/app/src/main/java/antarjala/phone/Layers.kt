package antarjala.phone

import android.annotation.SuppressLint
import android.graphics.Rect
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import antarjala.phone.Look.dp

/** What lies over the screen: the menu, a list, a question. Back takes the top one away. */
interface Layer {
    fun leave()
}

/** A screen of its own over the page, as the iPhone's Page: Back at the top, then a large heading. */
@SuppressLint("ViewConstructor")
open class Sheet(protected val app: MainActivity, name: String) : FrameLayout(app), Layer {
    val heading = Look.text(app, name, 32f, weight = 600)
    val back: LinearLayout
    val head = FrameLayout(app)

    init {
        isClickable = true
        setBackgroundColor(Look.ground)
        heading.isAccessibilityHeading = true
        back = LinearLayout(app).apply {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = app.dp(48)
            setPadding(app.dp(8), 0, app.dp(12), 0)
            background = Look.pressable(app, 0, 16)
            addView(Look.icon(app, R.drawable.back), LinearLayout.LayoutParams(app.dp(24), app.dp(24)))
            addView(Look.text(app, Core.word("Back"), 17f), LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginStart = app.dp(4) })
            contentDescription = Core.word("Back")
            setOnClickListener { leave() }
        }
        head.addView(back, FrameLayout.LayoutParams(WRAP_CONTENT, app.dp(48), Gravity.START or Gravity.CENTER_VERTICAL).apply { marginStart = app.dp(8) })
    }

    override fun leave() = app.away(this)

    /** The room the system's bars take, once it is known. */
    open fun inset() {}

    /** Room beside or below for the card of what is chosen in it. */
    open fun spare(side: Int, below: Int) {}

    /** Light or dark again, or another language: what it shows is made anew. */
    open fun wear() {
        setBackgroundColor(Look.ground)
        heading.setTextColor(Look.ink)
    }
}

/**
 * A screen of Settings: Back, the heading, then cards, made by [build] and made again by [refresh] when what they
 * show has changed. As the iPhone's Sheet (ios/Settings.swift).
 */
@SuppressLint("ViewConstructor")
class Page(app: MainActivity, private val title: () -> String, val low: Boolean = false, private val build: (Page) -> List<View>) : Sheet(app, title()) {
    // Jñānadvāra: a low page is the card of what is chosen in a list, under it; held sideways, beside it. The list stays in use.
    var under: Sheet? = null
    var gone: () -> Unit = {}
    private var room = 0 to 0
    private val cards = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL }
    private val columnView = LinearLayout(app)
    val scroll = android.widget.ScrollView(app)

    init {
        val inside = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(app.dp(16), 0, app.dp(16), app.dp(24))
            if (!low) addView(heading, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(8); bottomMargin = app.dp(16) })
            addView(cards, MATCH_PARENT, WRAP_CONTENT)
        }
        scroll.addView(inside, MATCH_PARENT, WRAP_CONTENT)
        addView(columnView.apply {
            orientation = LinearLayout.VERTICAL
            addView(head, LinearLayout.LayoutParams(MATCH_PARENT, if (low) WRAP_CONTENT else app.dp(56)))
            addView(scroll, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }, MATCH_PARENT, MATCH_PARENT)
        if (low) lower()
        inset()
        refresh()
    }

    override fun inset() {
        if (!low) return columnView.setPadding(0, app.top, room.first, app.navigation + room.second)
        val (w, h) = app.resources.displayMetrics.run { widthPixels to heightPixels }
        val beside = w > h
        val tall = (h * 0.52f).toInt()
        columnView.layoutParams = if (beside) LayoutParams(w / 2, MATCH_PARENT, Gravity.END) else LayoutParams(MATCH_PARENT, tall, Gravity.BOTTOM)
        columnView.setPadding(0, if (beside) app.top else 0, 0, app.navigation)
        under?.spare(if (beside) w / 2 else 0, if (beside) 0 else tall - app.navigation)
    }

    override fun spare(side: Int, below: Int) { room = side to below; inset() }

    /** The name and what closes the card, on a card of its own; above it the list is seen, and pressed. */
    private fun lower() {
        isClickable = false
        setBackgroundColor(0)
        columnView.isClickable = true
        val r = app.dp(20).toFloat()
        columnView.background = android.graphics.drawable.GradientDrawable().apply { setColor(Look.wash); cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f) }
        head.removeAllViews()
        heading.setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, 18f * Look.scale)
        heading.maxLines = 2
        heading.ellipsize = android.text.TextUtils.TruncateAt.END
        head.addView(heading, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.CENTER_VERTICAL).apply { marginStart = app.dp(16); marginEnd = app.dp(64); topMargin = app.dp(14); bottomMargin = app.dp(10) })
        head.addView(android.widget.ImageButton(app).apply {
            setImageResource(R.drawable.close)
            imageTintList = android.content.res.ColorStateList.valueOf(Look.ink)
            background = Look.pressable(app, 0, 24)
            contentDescription = Core.word("Close")
            setOnClickListener { leave() }
        }, FrameLayout.LayoutParams(app.dp(48), app.dp(48), Gravity.END or Gravity.CENTER_VERTICAL).apply { marginEnd = app.dp(8) })
    }

    override fun leave() {
        super.leave()
        under?.spare(0, 0)
        gone()
    }

    fun refresh() {
        val at = scroll.scrollY
        heading.text = title()
        cards.removeAllViews()
        build(this).forEachIndexed { i, one ->
            cards.addView(one, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { if (i > 0) topMargin = app.dp(16) })
        }
        scroll.post { scroll.scrollTo(0, at) }
    }

    override fun wear() {
        super.wear()
        if (low) { lower(); return refresh() }
        head.removeAllViews()
        (back.parent as? ViewGroup)?.removeView(back)
        (back.getChildAt(1) as TextView).apply { text = Core.word("Back"); setTextColor(Look.ink) }
        (back.getChildAt(0) as android.widget.ImageView).imageTintList = android.content.res.ColorStateList.valueOf(Look.ink)
        back.contentDescription = Core.word("Back")
        head.addView(back, FrameLayout.LayoutParams(WRAP_CONTENT, app.dp(48), Gravity.START or Gravity.CENTER_VERTICAL).apply { marginStart = app.dp(8) })
        refresh()
    }

    /** A note a moment over this screen. */
    fun say(text: String) = Note.show(app, text, this, app.navigation)

    companion object {
        /** A part of a card: a title, what it is for, and what to choose. */
        fun block(app: MainActivity, title: String, said: String? = null, body: View? = null): View = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(app.dp(16), app.dp(12), app.dp(16), app.dp(12))
            addView(Look.text(app, title, 16f))
            if (said != null) addView(Look.text(app, said, 14f, Look.quiet))
            if (body != null) addView(body, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(12) })
        }

        /** One of a few, side by side, the chosen one raised; each is pressed by its name. Below each other when they don't fit. */
        fun choices(app: MainActivity, all: List<Pair<String, String>>, now: String, then: (String) -> Unit): View {
            val line = LinearLayout(app).apply {
                isBaselineAligned = false   // a name on two lines keeps its place, and its whole ground
                background = Look.round(app, Look.wash, 12)
                setPadding(app.dp(2), app.dp(2), app.dp(2), app.dp(2))
            }
            for ((id, name) in all) line.addView(Look.text(app, name, 15f, weight = if (id == now) 600 else 400).apply {
                gravity = Gravity.CENTER
                minHeight = app.dp(44)
                setPadding(app.dp(8), app.dp(6), app.dp(8), app.dp(6))
                background = if (id == now) Look.round(app, Look.ground, 10) else Look.pressable(app, 0, 10)
                isSelected = id == now
                setOnClickListener { if (id != now) then(id) }
            }, LinearLayout.LayoutParams(0, MATCH_PARENT, 1f))
            return line
        }

        /** Swatches three to a line, all the same width, each with its name below. */
        fun swatches(app: MainActivity, all: List<Swatch>): View = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            val across = if (app.resources.configuration.fontScale > 1.3f || Look.scale > 1.3f) 2 else 3
            for (from in all.indices step across) addView(LinearLayout(app).apply {
                for (i in from until from + across) addView(all.getOrNull(i) ?: View(app), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply {
                    if (i > from) marginStart = app.dp(8)
                })
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { if (from > 0) topMargin = app.dp(8) })
        }
    }
}

/** A background to choose: its colours (or a picture), its name, a line around the chosen one. */
@SuppressLint("ViewConstructor")
class Swatch(app: MainActivity, name: String, colours: IntArray, picture: android.graphics.Bitmap?, on: Boolean, act: () -> Unit) : LinearLayout(app) {
    init {
        orientation = VERTICAL
        gravity = Gravity.CENTER_HORIZONTAL
        isClickable = true
        isSelected = on
        contentDescription = name
        setOnClickListener { act() }
        background = Look.pressable(app, 0, 12)
        setPadding(app.dp(4), app.dp(4), app.dp(4), app.dp(4))
        val look = if (picture != null) android.widget.ImageView(app).apply {
            setImageBitmap(picture); scaleType = android.widget.ImageView.ScaleType.CENTER_CROP
        } else View(app)
        look.background = android.graphics.drawable.GradientDrawable(android.graphics.drawable.GradientDrawable.Orientation.TL_BR,
            if (colours.isEmpty()) intArrayOf(Look.wash, Look.wash) else colours).apply {
            cornerRadius = app.dp(12).toFloat()
            setStroke(app.dp(if (on) 3 else 1), if (on) Look.ink else Look.line)
        }
        look.clipToOutline = true
        look.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        addView(look, LayoutParams(MATCH_PARENT, app.dp(56)))
        addView(Look.text(app, name, 13f, if (on) Look.ink else Look.quiet, if (on) 600 else 400).apply {
            gravity = Gravity.CENTER
            importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        }, LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(4) })
    }
}

/** Said a moment over the bar, or over what is in front, and gone by itself. */
object Note {
    private var last: TextView? = null
    val said get() = last?.text?.toString().orEmpty()

    fun show(app: MainActivity, text: String, home: ViewGroup, above: Int) {
        last?.let { (it.parent as? ViewGroup)?.removeView(it) }
        val note = Look.text(app, text, 15f, Look.ground).apply {
            gravity = Gravity.CENTER
            background = Look.round(app, Look.ink, 16)
            setPadding(app.dp(16), app.dp(12), app.dp(16), app.dp(12))
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
            alpha = 0f
        }
        last = note
        home.addView(note, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply {
            bottomMargin = above + app.dp(8)
            marginStart = app.dp(16); marginEnd = app.dp(16)
        })
        note.animate().alpha(1f).setDuration(Look.moving(200)).withEndAction {
            note.animate().alpha(0f).setStartDelay(2800).setDuration(Look.moving(300)).withEndAction {
                (note.parent as? ViewGroup)?.removeView(note)
                if (last === note) last = null
            }
        }
    }
}

/** A question with one answer that acts, as the iPhone's alerts: Cancel, and the answer. */
@SuppressLint("ViewConstructor")
class Ask(
    private val app: MainActivity, title: String, yes: String, destructive: Boolean,
    note: String? = null, fields: List<Pair<String, String>> = emptyList(), then: (List<String>) -> Unit,
) : FrameLayout(app), Layer {
    /** What is typed in it, one for each field, for the test. */
    val boxes = fields.map { (hint, text) -> field(app, hint, text, secret(hint)) }

    companion object {
        /** What is typed here is not shown: by its English name, or that name in the language in use. */
        private fun secret(hint: String) = listOf("password", "passphrase", "api key", "token", "secret").any { hint.contains(it, ignoreCase = true) } ||
            listOf("Master password", "New master password", "Password", "API key").any { hint == Core.word(it) }

        fun field(app: MainActivity, hint: String, text: String, secret: Boolean) = EditText(app).apply {
            this.hint = hint
            setText(text)
            setSingleLine()
            textSize = 16f
            setTextColor(Look.ink)
            setHintTextColor(Look.quiet)
            inputType = android.text.InputType.TYPE_CLASS_TEXT or
                if (secret) android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD else android.text.InputType.TYPE_TEXT_VARIATION_URI
            if (secret) importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO   // not for another password manager to offer to keep
            textDirection = View.TEXT_DIRECTION_LTR
            background = Look.round(app, Look.wash, 12)
            setPadding(app.dp(12), 0, app.dp(12), 0)
            minHeight = app.dp(48)
        }

        fun answer(app: MainActivity, word: String, colour: Int, act: () -> Unit) = Look.text(app, word, 17f, colour, 600).apply {
            gravity = Gravity.CENTER
            minHeight = app.dp(48)
            setPadding(app.dp(16), 0, app.dp(16), 0)
            background = Look.pressable(app, 0, 16)
            setOnClickListener { act() }
        }
    }

    init {
        setBackgroundColor(0x66000000)
        isClickable = true
        setOnClickListener { leave() }
        val box = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            background = Look.round(app, Look.ground, 24)
            setPadding(app.dp(24), app.dp(24), app.dp(16), app.dp(12))
            isClickable = true
            addView(Look.text(app, title, 18f, weight = 600))
            if (note != null) addView(Look.text(app, note, 15f, Look.quiet), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(8) })
            for (box in boxes) addView(box, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(12); marginEnd = app.dp(8) })
            addView(LinearLayout(app).apply {
                gravity = Gravity.END
                addView(answer(app, Core.word("Cancel"), Look.ink) { leave() })
                addView(answer(app, yes, if (destructive) Look.alarm else Look.ink) { leave(); then(boxes.map { box -> box.text.toString().let { if (box.hint in listOf("Master password", "New master password").map(Core::word)) it else it.trim() } }) })
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(16) })
        }
        addView(box, LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.CENTER).apply { marginStart = app.dp(32); marginEnd = app.dp(32) })
    }

    override fun leave() = app.away(this)
}

/** For the tests: what can be pressed is big enough and on the screen, and no words are cut. */
object Measure {
    fun room(root: View): String {
        val bad = ArrayList<String>()
        val whole = Rect().also { root.getGlobalVisibleRect(it) }
        val least = root.context.dp(44) - 1
        fun look(v: View) {
            if (v.visibility != View.VISIBLE || v.alpha == 0f) return
            val at = IntArray(2).also(v::getLocationOnScreen)
            if (v.isClickable && v !is EditText && v !== root && v !is Layer && v.height > 0) {
                val name = v.contentDescription ?: (v as? TextView)?.text ?: "?"
                if (v.width < least || v.height < least) bad += "$name is ${v.width} by ${v.height}"
                if (generateSequence(v.parent) { it.parent }.none { it is android.widget.HorizontalScrollView } && (at[0] < whole.left - 1 || at[0] + v.width > whole.right + 1)) bad += "$name is past the side"
            }
            if (v is TextView && v !is EditText && v.maxLines == Int.MAX_VALUE && v.layout != null && v.text.isNotEmpty()) {
                if (v.layout.height > v.height - v.totalPaddingTop - v.totalPaddingBottom + 1) bad += "“${v.text}” is cut"
            }
            if (v is ViewGroup) for (i in 0 until v.childCount) look(v.getChildAt(i))
        }
        look(root)
        return if (bad.isEmpty()) "ok" else bad.joinToString("; ")
    }

    /** Jñānadvāra's row of five: big enough, on one line, in order, the door in the middle; the address above the page. */
    private fun row(app: MainActivity, box: (View) -> Rect): String {
        val bad = ArrayList<String>()
        val least = app.dp(44) - 1
        val line = box(app.foot)
        val all = listOf("back" to app.back, "forward" to app.ahead, "door" to app.door, "tabs" to app.count, "menu" to app.menu).map { it.first to box(it.second) }
            .let { if (app.foot.layoutDirection == View.LAYOUT_DIRECTION_RTL) it.reversed() else it }
        for ((i, one) in all.withIndex()) {
            val (name, f) = one
            if (f.width() < least || f.height() < least) bad += "$name is ${f.width()} by ${f.height()}"
            if (f.left < line.left + app.dp(8) - 1 || f.right > line.right - app.dp(8) + 1) bad += "$name is too near the side"
            if (kotlin.math.abs(f.centerY() - line.centerY()) > 1) bad += "$name is off the line"
            if (i > 0 && f.left < all[i - 1].second.right) bad += "$name is over ${all[i - 1].first}"
        }
        if (kotlin.math.abs(all[2].second.centerX() - line.centerX()) > app.dp(5)) bad += "the door is not in the middle"
        if (app.field.isShown && box(app.field).bottom > box(app.newTab.parent as View).top + app.dp(57)) bad += "the address is not above the page"
        return if (bad.isEmpty()) "ok" else bad.joinToString("; ")
    }

    /** The bar's buttons where they belong: big enough, apart, on one line, Back at the start and the count at the end. */
    fun place(app: MainActivity): String {
        val bad = ArrayList<String>()
        fun box(v: View) = IntArray(2).also(v::getLocationOnScreen).let { Rect(it[0], it[1], it[0] + v.width, it[1] + v.height) }
        val least = app.dp(44) - 1
        if (Look.door) return row(app, ::box)
        val shown = listOf("back" to app.back, "address" to app.field, "count" to app.count).filter { it.second.isShown }.map { it.first to box(it.second) }
        val width = app.resources.displayMetrics.widthPixels
        val line = box(app.bar).centerY()
        val rtl = app.bar.layoutDirection == View.LAYOUT_DIRECTION_RTL
        for ((i, one) in shown.withIndex()) {
            val (name, f) = one
            if (f.width() < least || f.height() < least) bad += "$name is ${f.width()} by ${f.height()}"
            if (f.left < app.dp(8) - 1 || f.right > width - app.dp(8) + 1) bad += "$name is too near the side"
            if (kotlin.math.abs(f.centerY() - line) > 1) bad += "$name is off the line"
            for ((other, g) in shown.drop(i + 1)) if (Rect.intersects(f, g)) bad += "$name is over $other"
            val start = (f.centerX() < width / 2) != rtl
            if (name == "back" && !start) bad += "back is on the wrong side"
            if (name == "count" && start) bad += "count is on the wrong side"
        }
        val menu = box(app.menu)
        val field = box(app.field)
        if ((if (rtl) field.right - menu.right else menu.left - field.left) > 1 || kotlin.math.abs(menu.centerY() - field.centerY()) > 1) bad += "the menu is out of its place"
        return if (bad.isEmpty()) "ok" else bad.joinToString("; ")
    }
}


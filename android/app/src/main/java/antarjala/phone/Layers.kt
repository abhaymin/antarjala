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
        note.animate().alpha(1f).setDuration(200).withEndAction {
            note.animate().alpha(0f).setStartDelay(2800).setDuration(300).withEndAction {
                (note.parent as? ViewGroup)?.removeView(note)
                if (last === note) last = null
            }
        }
    }
}

/** A question with one answer that acts, as the iPhone's alerts: Cancel, and the answer. */
@SuppressLint("ViewConstructor")
class Ask(private val app: MainActivity, title: String, yes: String, destructive: Boolean, then: () -> Unit) : FrameLayout(app), Layer {
    init {
        setBackgroundColor(0x66000000)
        isClickable = true
        setOnClickListener { leave() }
        fun answer(word: String, colour: Int, act: () -> Unit) = Look.text(app, word, 17f, colour, 600).apply {
            gravity = Gravity.CENTER
            minHeight = app.dp(48)
            setPadding(app.dp(16), 0, app.dp(16), 0)
            background = Look.pressable(app, 0, 16)
            setOnClickListener { leave(); act() }
        }
        val box = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            background = Look.round(app, Look.ground, 24)
            setPadding(app.dp(24), app.dp(24), app.dp(16), app.dp(12))
            isClickable = true
            addView(Look.text(app, title, 18f, weight = 600))
            addView(LinearLayout(app).apply {
                gravity = Gravity.END
                addView(answer(Core.word("Cancel"), Look.ink) {})
                addView(answer(yes, if (destructive) Look.alarm else Look.ink, then))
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
                if (at[0] < whole.left - 1 || at[0] + v.width > whole.right + 1) bad += "$name is past the side"
            }
            if (v is TextView && v !is EditText && v.maxLines == Int.MAX_VALUE && v.layout != null && v.text.isNotEmpty()) {
                if (v.layout.height > v.height - v.totalPaddingTop - v.totalPaddingBottom + 1) bad += "“${v.text}” is cut"
            }
            if (v is ViewGroup) for (i in 0 until v.childCount) look(v.getChildAt(i))
        }
        look(root)
        return if (bad.isEmpty()) "ok" else bad.joinToString("; ")
    }

    /** The bar's buttons where they belong: big enough, apart, on one line, Back at the start and the count at the end. */
    fun place(app: MainActivity): String {
        val bad = ArrayList<String>()
        fun box(v: View) = IntArray(2).also(v::getLocationOnScreen).let { Rect(it[0], it[1], it[0] + v.width, it[1] + v.height) }
        val least = app.dp(44) - 1
        val shown = listOf("back" to app.back, "address" to app.field, "count" to app.count).map { it.first to box(it.second) }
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
        val field = shown[1].second
        if ((if (rtl) field.right - menu.right else menu.left - field.left) > 1 || kotlin.math.abs(menu.centerY() - field.centerY()) > 1) bad += "the menu is out of its place"
        return if (bad.isEmpty()) "ok" else bad.joinToString("; ")
    }
}


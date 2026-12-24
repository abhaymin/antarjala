package antarjala.phone

import android.annotation.SuppressLint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.ForegroundColorSpan
import android.text.style.StyleSpan
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import antarjala.phone.Look.dp

/** The menu of the page in front, as a sheet from below: what one does with the page, then where one goes (ios/Menu.swift). */
@SuppressLint("ViewConstructor")
class Menu(private val app: MainActivity) : FrameLayout(app), Layer {
    private val all = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL }
    private val sheet = FrameLayout(app)

    init {
        setBackgroundColor(0x52000000)
        isClickable = true
        setOnClickListener { leave() }
        contentDescription = Core.word("Menu")
        val grab = View(app).apply { background = Look.round(app, Look.wash, 2) }
        sheet.apply {
            isClickable = true
            background = GradientDrawable().apply {
                setColor(Look.ground)
                val r = app.dp(32).toFloat()
                cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
            }
            addView(grab, LayoutParams(app.dp(36), app.dp(4), Gravity.CENTER_HORIZONTAL).apply { topMargin = app.dp(8) })
            addView(ScrollView(app).apply { addView(all) }, LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(24) })
        }
        addView(sheet, LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
        all.setPadding(0, 0, 0, app.navigation + app.dp(8))
        fill()
        // No higher than most of the screen: the rest scrolls.
        post {
            val most = (height * 0.9f).toInt()
            if (sheet.height > most) sheet.layoutParams = (sheet.layoutParams as LayoutParams).apply { height = most }
        }
        sheet.translationY = app.dp(400).toFloat()
        sheet.animate().translationY(0f).setDuration(Look.moving(200))
    }

    override fun leave() = app.away(this)

    /** Once the sheet is away, so that what comes next has the screen. */
    private fun then(act: () -> Unit): (Row) -> Unit = { leave(); act() }

    private fun fill() {
        val url = app.url
        if (app.front.lost == null && (url.startsWith("http:") || url.startsWith("https:"))) page(url)
        for ((icon, word, kind) in listOf(Triple(R.drawable.bookmark, "Bookmarks", Shelf.Kind.Bookmarks),
            Triple(R.drawable.clock, "History", Shelf.Kind.History), Triple(R.drawable.download, "Downloads", Shelf.Kind.Downloads))) {
            all.addView(Row(app, icon, Core.word(word), act = then { app.lay(Shelf(app, kind)) }))
        }
        val keeper = app.prefs.optString("passwords", "browser")
        if (keeper == "browser" || keeper == "bitwarden") {
            all.addView(Row(app, R.drawable.key, Core.word("Passwords"), act = then { app.lay(app.vault.listPage()) }))
        }
        if (app.prefs.optBoolean("ai_enabled")) {
            all.addView(Row(app, R.drawable.sparkles, Core.word("AI Assistant"), act = then { app.lay(AiChat(app)) }))
        }
        all.addView(Row(app, R.drawable.gear, Core.word("Settings"), act = then { app.showSettings() }))
    }

    private fun page(url: String) {
        val site = Core.ask("site", "url" to url)
        all.addView(head(url), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = app.dp(16) })
        val can = app.page?.canGoForward() == true
        val marked = site.optBoolean("marked")
        val tools = listOf(
            Tool(R.drawable.reload, "Reload", true, false) { app.again() },
            Tool(R.drawable.forward, "Forward", can, false) { app.page?.goForward() },
            Tool(if (marked) R.drawable.bookmarked else R.drawable.bookmark, "Bookmark", true, marked) { app.bookmark(!marked) },
            Tool(R.drawable.share, "Share", true, false) { app.share() },
        )
        // Four in a line; two by two when the words need the room.
        val big = app.resources.configuration.fontScale >= 1.5f
        val lines = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL; setPadding(app.dp(16), 0, app.dp(16), app.dp(8)) }
        tools.chunked(if (big) 2 else 4).forEach { part ->
            lines.addView(LinearLayout(app).apply {
                part.forEachIndexed { i, t -> addView(tool(t), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { if (i > 0) marginStart = app.dp(8) }) }
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { if (lines.childCount > 0) topMargin = app.dp(8) })
        }
        all.addView(lines)
        all.addView(Row(app, R.drawable.find, Core.word("Find on page"), act = then { app.find() }))
        all.addView(Row(app, R.drawable.reading, Core.word("Reading mode"), end = Row.End.Check(app.front.reading), act = then { app.read() }))
        for ((icon, word, what) in listOf(Triple(R.drawable.shield, "Block ads and trackers", "shield"), Triple(R.drawable.moon, "Darken this site", "dusk"))) {
            all.addView(Row(app, icon, Core.word(word), end = Row.End.On(site.optBoolean(what))) { row ->
                val shown = row.toggle ?: return@Row
                shown.on = app.turn(what, !shown.on)
            })
        }
        all.addView(View(app).apply { setBackgroundColor(Look.line) }, LinearLayout.LayoutParams(MATCH_PARENT, 1).apply {
            topMargin = app.dp(8); marginStart = app.dp(16); marginEnd = app.dp(16); bottomMargin = app.dp(8)
        })
    }

    private class Tool(val icon: Int, val word: String, val can: Boolean, val on: Boolean, val act: () -> Unit)

    /** A press with its picture over its name. */
    private fun tool(t: Tool) = LinearLayout(app).apply {
        orientation = LinearLayout.VERTICAL
        gravity = Gravity.CENTER
        minimumHeight = app.dp(64)
        setPadding(app.dp(4), app.dp(8), app.dp(4), app.dp(8))
        background = Look.pressable(app, Look.wash, 16)
        addView(Look.icon(app, t.icon), LinearLayout.LayoutParams(app.dp(24), app.dp(24)))
        addView(Look.text(app, Core.word(t.word), 12f, lines = 1).apply { gravity = Gravity.CENTER },
            LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(4) })
        isEnabled = t.can
        for (i in 0 until childCount) getChildAt(i).alpha = if (t.can) 1f else 0.4f
        contentDescription = Core.word(t.word)
        isSelected = t.on
        setOnClickListener { leave(); t.act() }
    }

    /** Whose page it is: the name that counts in bold, and whether the way to it is closed to others. */
    private fun head(url: String): View {
        val host = Core.ask("host", "url" to url).optString("text")
        val closed = url.startsWith("https:") && app.page?.certificate != null
        val way = Core.word(if (closed) "Secure connection" else "Not secure")
        val name = Look.text(app, "", 16f).apply { text = named(host) }
        val below = LinearLayout(app).apply {
            gravity = Gravity.CENTER_VERTICAL
            if (closed) addView(Look.icon(app, R.drawable.shield, Look.quiet, 14), LinearLayout.LayoutParams(app.dp(14), app.dp(14)).apply { marginEnd = app.dp(4) })
            addView(Look.text(app, way, 13f, Look.quiet))
        }
        return LinearLayout(app).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(app.dp(16), 0, app.dp(16), 0)
            addView(Look.chip(app, Core.ask("letter", "title" to app.front.title, "url" to url).optString("text"), host, 40), LinearLayout.LayoutParams(app.dp(40), app.dp(40)))
            addView(LinearLayout(app).apply { orientation = LinearLayout.VERTICAL; addView(name); addView(below) },
                LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = app.dp(16) })
            contentDescription = "$host, $way"
            isAccessibilityHeading = true
        }
    }

    companion object {
        /** "notes." quiet, "fieldnotes.example" bold: the end of a name says whose it is. */
        fun named(host: String): CharSequence {
            val parts = host.split('.')
            val n = parts.size
            val keep = if (parts.all { it.toIntOrNull() != null } || n < 3) n else if (parts[n - 1].length == 2 && parts[n - 2].length <= 3) 3 else 2
            val own = parts.takeLast(keep).joinToString(".")
            return SpannableStringBuilder(host).apply {
                setSpan(ForegroundColorSpan(Look.quiet), 0, host.length - own.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                setSpan(StyleSpan(Typeface.BOLD), host.length - own.length, host.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
        }
    }
}

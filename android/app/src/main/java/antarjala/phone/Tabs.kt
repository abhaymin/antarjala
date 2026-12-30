package antarjala.phone

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.GridLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import antarjala.phone.Look.dp
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.Executors
import org.json.JSONObject
import org.wpewebkit.wpeview.UserContent
import org.wpewebkit.wpeview.WebView

/**
 * One tab, as the iPhone has it (ios/Tabs.swift). Only the one in front and the two used before it keep a live page;
 * the rest keep the address, the picture and, until the app is closed, the way back.
 */
class Tab(val secret: Boolean = false, private val kept: JSONObject = JSONObject()) {
    var url: String = kept.optString("url")
    var loaded = ""                     // where the page there is came from, not one still on its way
    var leaving = false                 // a load has started, and its page is not here yet
    var title: String = kept.optString("title")
    var titled = ""   // the title its visit was kept with
    var group: Long = kept.optLong("group")
    var view: WebView? = null
    var content: UserContent? = null
    var way: ByteArray? = null          // the page and its history, while there is no view
    var waiting = false                 // for the ad blocker, before the first load
    var shown = false                   // the page has something to show
    var lost: String? = null            // the address that could not be opened, while the card says so
    var why = ""
    var died = false
    var used = 0
    var owed = false                    // its visit, until there is a title
    var reading = false                 // the article alone
    var dusky = false                   // darkened by us
    var deaths = 0                      // times in a row its page stopped
    var fell = 0L

    val blank get() = url.isEmpty() && view == null

    val name: String
        get() = when {
            blank -> Core.word("New tab")
            title.isNotEmpty() -> title
            else -> Core.ask("host", "url" to url).optString("text")
        }

    val saved: JSONObject
        get() = JSONObject(kept.toString()).put("url", url).put("title", title).put("private", secret).put("group", group)

    // A picture is kept beside the caches, so the grid is not bare after a start. A private tab's never is.
    private val file: String?
        get() = if (secret || url.isEmpty()) null
        else MessageDigest.getInstance("SHA-256").digest(url.toByteArray()).take(16).joinToString("") { "%02x".format(it) }

    private var own: Bitmap? = null

    var picture: Bitmap?
        get() = own
        set(made) {
            own = made ?: return
            val name = file ?: return
            writer.execute { runCatching { File(shelf, name).outputStream().use { made.compress(Bitmap.CompressFormat.JPEG, 70, it) } } }
        }

    /** The picture from the disk, read away from the screen's own work. */
    fun fetch(then: (Bitmap?) -> Unit) {
        val name = file ?: return then(own)
        if (own != null) return then(own)
        writer.execute {
            val made = BitmapFactory.decodeFile(File(shelf, name).path)
            shelf.post { if (made != null && own == null) own = made; then(own) }
        }
    }

    companion object {
        lateinit var shelf: File
        private val writer = Executors.newSingleThreadExecutor()
        private lateinit var poster: View
        private fun File.post(run: () -> Unit) = poster.post(run)

        fun setUp(c: Context, any: View) {
            shelf = c.cacheDir.resolve("tabs").apply { mkdirs() }
            poster = any
        }

        fun tidy(tabs: List<Tab>) {
            val keep = tabs.mapNotNull { it.file }.toSet()
            writer.execute { shelf.listFiles()?.filter { it.name !in keep }?.forEach { it.delete() } }
        }
    }
}

/**
 * The open tabs, as pictures, two to a row. Its bar lies where the page's does: New tab where Back was, Done where the
 * count was, and between them which side is shown, the regular tabs or the private ones.
 * Jñānadvāra's is a list of names below the page it came from, with the door between the other side and Done.
 */
@SuppressLint("ViewConstructor")
class Grid(private val app: MainActivity) : FrameLayout(app) {
    var secret = false
        private set
    lateinit var plus: ImageButton
    lateinit var done: TextView
    lateinit var regular: TextView
    lateinit var secretly: TextView
    private val heading = Look.text(app, "", 24f, weight = 600)
    private val hint = Look.text(app, "", 14f)
    private val cards = GridLayout(app)
    private val scroll = ScrollView(app)
    private val backdrop = Backdrop(app)
    private val peek = FrameLayout(app)   // the page in front, its top alone

    init {
        isClickable = true   // nothing under it is pressed through it
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
        build()
    }

    private fun build() = with(Look) {
        removeAllViews()
        setBackgroundColor(frame)
        heading.setTextColor(ink)
        heading.isAccessibilityHeading = true
        hint.setTextColor(quiet)
        for (kept in listOf(heading, hint, cards, scroll)) (kept.parent as? android.view.ViewGroup)?.removeView(kept)   // made again: they move to the new
        cards.columnCount = if (door) 1 else 2
        cards.useDefaultMargins = false
        val inside = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            val side = app.dp(if (door) 6 else 16)
            setPadding(side, app.dp(16), side, app.dp(16))
            for (words in listOf(heading, hint)) words.setPadding(app.dp(16) - side, 0, app.dp(16) - side, 0)
            addView(heading, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = app.dp(if (door) 8 else 16) })
            addView(cards, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(hint, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(24) })
        }
        scroll.removeAllViews()
        scroll.addView(inside)
        plus = if (door) leaf(app, R.drawable.plus, Core.word("New tab")) { app.open(secret) } else ImageButton(app).apply {
            setImageResource(R.drawable.plus)
            imageTintList = android.content.res.ColorStateList.valueOf(ink)
            background = pressable(app, 0, 24)
            contentDescription = Core.word("New tab")
            setOnClickListener { app.open(secret) }
        }
        done = text(app, Core.word("Done"), 17f, weight = 600).apply {
            gravity = Gravity.CENTER
            minWidth = app.dp(64)
            background = pressable(app, 0, 16)
            setPadding(app.dp(8), 0, app.dp(8), 0)
            setOnClickListener { app.showGrid(false) }
        }
        fun side(word: String, private: Boolean) = text(app, Core.word(word), 16f).apply {
            gravity = Gravity.CENTER
            setOnClickListener { side(private) }
        }
        regular = side("Tabs", false)
        secretly = side("Private", true).apply { contentDescription = Core.word("Private tabs") }
        val choice = if (door) null else LinearLayout(app).apply {
            background = round(app, wash, 16)
            addView(regular, LinearLayout.LayoutParams(app.dp(88), MATCH_PARENT))
            addView(secretly, LinearLayout.LayoutParams(app.dp(88), MATCH_PARENT))
        }
        val bar = if (door) FrameLayout(app).apply {
            // One side is shown; the other is named, in its place.
            for (side in listOf(regular, secretly)) {
                side.background = pressable(app, 0, 16)
                side.minWidth = app.dp(64)
                side.setPadding(app.dp(8), 0, app.dp(8), 0)
                addView(side, LayoutParams(WRAP_CONTENT, app.dp(48), Gravity.CENTER_VERTICAL or Gravity.START).apply { marginStart = app.dp(12) })
            }
            addView(plus, LayoutParams(app.dp(48), app.dp(48), Gravity.CENTER))
            addView(done, LayoutParams(WRAP_CONTENT, app.dp(48), Gravity.CENTER_VERTICAL or Gravity.END).apply { marginEnd = app.dp(12) })
        } else FrameLayout(app).apply {
            addView(plus, LayoutParams(app.dp(48), app.dp(48), Gravity.CENTER_VERTICAL or Gravity.START).apply { marginStart = app.dp(8) })
            addView(choice, LayoutParams(WRAP_CONTENT, app.dp(40), Gravity.CENTER))
            addView(done, LayoutParams(WRAP_CONTENT, app.dp(48), Gravity.CENTER_VERTICAL or Gravity.END).apply { marginEnd = app.dp(12) })
        }
        val whole = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            if (door) {
                (peek.parent as? android.view.ViewGroup)?.removeView(peek)
                addView(peek, LinearLayout.LayoutParams(MATCH_PARENT, app.dp(88)).apply { marginStart = app.dp(6); marginEnd = app.dp(6) })
            }
            addView(scroll, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            addView(bar, LinearLayout.LayoutParams(MATCH_PARENT, app.dp(56)))
        }
        addView(backdrop, MATCH_PARENT, MATCH_PARENT)
        addView(whole, MATCH_PARENT, MATCH_PARENT)
    }

    /** The background, when it is behind the grid too; private's is noir while private tabs are always dark. */
    private fun behind() {
        val on = app.prefs.optBoolean("wall_behind")
        backdrop.visibility = if (on) VISIBLE else GONE
        setBackgroundColor(if (on) Look.ground else Look.frame)
        if (on) backdrop.dress(app.prefs, Look.dark, secret && app.prefs.optString("private_look", "dark") != "own", app.home)
        val light = on && backdrop.dark
        heading.setTextColor(if (light) 0xffededed.toInt() else Look.ink)
        hint.setTextColor(if (light) 0xffa6a6a6.toInt() else Look.quiet)
    }

    /** Made again for a change of light or language. */
    fun dress() { build(); side(secret) }

    fun side(private: Boolean) {
        secret = private
        heading.text = Core.word(if (private) "Private tabs" else "Tabs")
        hint.text = Core.fill("Private tabs are never saved. They close when you close {app}.")
        hint.visibility = if (private) VISIBLE else GONE
        behind()
        if (Look.door) {
            regular.visibility = if (private) VISIBLE else GONE
            secretly.visibility = if (private) GONE else VISIBLE
        } else for ((one, on) in listOf(regular to !private, secretly to private)) with(Look) {
            one.background = if (on) round(app, ground, 16).apply { setStroke(app.dp(2), wash) } else null
            one.typeface = android.graphics.Typeface.create(android.graphics.Typeface.DEFAULT, if (on) 600 else 400, false)
            one.isSelected = on
        }
        fill()
    }

    fun fill() {
        cards.removeAllViews()
        if (Look.door) {
            look()
            for (tab in app.tabs) if (tab.secret == secret) cards.addView(line(tab), GridLayout.LayoutParams(GridLayout.spec(GridLayout.UNDEFINED), GridLayout.spec(GridLayout.UNDEFINED, GridLayout.FILL, 1f)).apply { width = 0 })
            return
        }
        val width = (app.resources.displayMetrics.widthPixels - app.dp(16) * 3) / 2
        app.tabs.filter { it.secret == secret }.forEachIndexed { i, tab ->
            cards.addView(card(tab), GridLayout.LayoutParams().apply {
                this.width = width
                height = app.dp(240)
                if (i % 2 == 1) marginStart = app.dp(16)
                if (i >= 2) topMargin = app.dp(16)
            })
        }
    }

    /** The top of the page in front, as if the list had come up over it; pressed, the page again. */
    private fun look() = with(Look) {
        peek.removeAllViews()
        val tab = app.front
        peek.visibility = if (tab.blank || tab.secret != secret) GONE else VISIBLE
        peek.background = round(app, ground, 14, line, 1).apply { val r = app.dp(14).toFloat(); cornerRadii = floatArrayOf(0f, 0f, 0f, 0f, r, r, r, r) }
        peek.clipToOutline = true
        peek.contentDescription = tab.name
        peek.setOnClickListener { app.showGrid(false) }
        val picture = ImageView(app).apply { scaleType = ImageView.ScaleType.MATRIX; importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }
        peek.addView(picture, MATCH_PARENT, MATCH_PARENT)
        tab.fetch { made ->
            made ?: return@fetch
            picture.setImageBitmap(made)
            picture.post { val by = picture.width.toFloat() / made.width; picture.imageMatrix = android.graphics.Matrix().apply { setScale(by, by) } }
        }
    }

    /** A tab as a line: its letter, its name over its site, and what closes it. The one in front lies on a ground of its own. */
    private fun line(tab: Tab): View = with(Look) {
        val front = tab === app.front
        val host = Core.ask("host", "url" to tab.url).optString("text")
        val letter = chip(app, Core.ask("letter", "title" to tab.title, "url" to tab.url).optString("text").ifEmpty { "+" }, host, 26)
        if (front) { letter.background = round(app, leaf, 8); letter.setTextColor(onLeaf) }
        val light = !front && app.prefs.optBoolean("wall_behind") && backdrop.dark   // on the background itself
        LinearLayout(app).apply {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = app.dp(56)
            setPadding(app.dp(12), app.dp(4), app.dp(4), app.dp(4))
            background = pressable(app, if (front) wash else 0, 12)
            addView(letter)
            addView(LinearLayout(app).apply {
                orientation = LinearLayout.VERTICAL
                addView(text(app, tab.name, 16f, if (light) CREAM else ink, if (front) 600 else 400, 1))
                if (host.isNotEmpty() && host != tab.name) addView(text(app, host, 13f, if (light) CREAM else quiet, lines = 1).apply { textDirection = View.TEXT_DIRECTION_LTR })
            }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = app.dp(12) })
            addView(ImageButton(app).apply {
                setImageResource(R.drawable.close)
                imageTintList = android.content.res.ColorStateList.valueOf(if (light) CREAM else ink)
                background = pressable(app, 0, 24)
                contentDescription = Core.word("Close") + ", " + tab.name
                setOnClickListener { app.close(tab) }
            }, LinearLayout.LayoutParams(app.dp(48), app.dp(48)))
            contentDescription = listOf(tab.name, host).filter(String::isNotEmpty).distinct().joinToString(", ")
            isSelected = front
            setOnClickListener { app.bring(tab); app.showGrid(false) }
        }
    }

    /** A tab's picture under its name, with a button that closes it; the one in front has a line around it. */
    private fun card(tab: Tab): View = with(Look) {
        val front = tab === app.front
        val picture = ImageView(app).apply {
            scaleType = ImageView.ScaleType.MATRIX
            setBackgroundColor(ground)
            importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        tab.fetch { made ->
            made ?: return@fetch
            picture.setImageBitmap(made)
            // Its top, as wide as the card.
            picture.post {
                val by = picture.width.toFloat() / made.width
                picture.imageMatrix = android.graphics.Matrix().apply { setScale(by, by) }
            }
        }
        val close = ImageButton(app).apply {
            setImageResource(R.drawable.close)
            imageTintList = android.content.res.ColorStateList.valueOf(ink)
            background = pressable(app, 0, 20)
            contentDescription = Core.word("Close")
            setOnClickListener { app.close(tab) }
        }
        val head = LinearLayout(app).apply {
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(card)
            setPadding(app.dp(8), 0, 0, 0)
            addView(chip(app, Core.ask("letter", "title" to tab.title, "url" to tab.url).optString("text").ifEmpty { "+" }, Core.ask("host", "url" to tab.url).optString("text")))
            addView(text(app, tab.name, 13f, weight = if (front) 600 else 400, lines = 1),
                LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = app.dp(8) })
            addView(close, LinearLayout.LayoutParams(app.dp(40), app.dp(40)))
        }
        val inner = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            background = round(app, ground, 16, line, 1)
            clipToOutline = true
            setPadding(1, 1, 1, 1)
            addView(head, LinearLayout.LayoutParams(MATCH_PARENT, app.dp(40)))
            addView(picture, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
        // The one in front has a ring around it, apart from the card, so it shows on any page.
        FrameLayout(app).apply {
            val gap = app.dp(4)
            setPadding(gap, gap, gap, gap)
            if (front) background = round(app, 0, 20, ink, 2)
            addView(inner, MATCH_PARENT, MATCH_PARENT)
            contentDescription = tab.name
            isSelected = front
            setOnClickListener { app.bring(tab); app.showGrid(false) }
        }
    }
}

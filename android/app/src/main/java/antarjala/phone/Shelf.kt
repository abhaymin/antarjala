package antarjala.phone

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.text.format.DateFormat
import android.text.format.DateUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.PopupMenu
import antarjala.phone.Look.dp
import java.io.File
import java.util.Calendar

/** The bookmarks, the history and the downloads: a list, with a field to look in it (ios/Shelf.swift). */
@SuppressLint("ViewConstructor")
class Shelf(app: MainActivity, private val kind: Kind) : Sheet(app, Core.word(kind.word)) {
    enum class Kind(val word: String, val look: String, val none: String) {
        Bookmarks("Bookmarks", "Search bookmarks", "No bookmarks yet"),
        History("History", "Search history", "No history yet"),
        Downloads("Downloads", "Search downloads", "No downloads yet"),
    }

    private class Entry(val url: String, val title: String, val note: String, val file: String = "", val done: Boolean = true, val last: Long = 0)
    private class Day(val name: String, val from: Long)

    private var items: List<Any> = listOf()   // days and entries, in order
    private var dlFilter = "all"
    val field = EditText(app)
    private val empty = Look.text(app, "", 16f, Look.quiet).apply { gravity = Gravity.CENTER }
    private val list = ListView(app)
    private val rows = Rows()
    private val clear = Look.text(app, Core.word(if (kind == Kind.Downloads) "Clear finished" else "Clear history"), 17f).apply {
        gravity = Gravity.CENTER
        minHeight = app.dp(48)
        setPadding(app.dp(12), 0, app.dp(12), 0)
        background = Look.pressable(app, 0, 16)
        setOnClickListener {
            if (kind == Kind.Downloads) {
                app.downloads.clearFinished()
                fill()
            } else {
                app.lay(Ask(app, Core.word("Clear history"), Core.word("Delete"), true) { forget("from" to 0) })
            }
        }
    }
    private val filterBox = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL }

    val names get() = items.filterIsInstance<Entry>().map { it.title }

    init {
        field.apply {
            hint = Core.word(kind.look)
            contentDescription = hint
            setTextColor(Look.ink)
            setHintTextColor(Look.quiet)
            textSize = 16f
            background = Look.round(app, Look.wash, 16)
            setPadding(app.dp(16), 0, app.dp(16), 0)
            minHeight = app.dp(44)
            setSingleLine()
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: Editable?) = fill()
            })
        }
        val header = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(app.dp(16), app.dp(8), app.dp(16), app.dp(8))
            addView(heading)
            addView(field, LinearLayout.LayoutParams(MATCH_PARENT, app.dp(44)).apply { topMargin = app.dp(16) })
            if (kind == Kind.Downloads) {
                addView(filterBox, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(12) })
                drawFilters()
            }
        }
        list.addHeaderView(header, null, false)
        list.divider = null
        list.adapter = rows
        list.setOnItemClickListener { _, _, at, _ -> (items.getOrNull(at - 1) as? Entry)?.let { if (Look.door && kind == Kind.Downloads) choose(it, at) else open(it) } }
        list.setOnItemLongClickListener { _, view, at, _ -> (items.getOrNull(at - 1) as? Entry)?.let { more(view, it) }; true }
        if (kind == Kind.History || kind == Kind.Downloads) {
            head.addView(clear, FrameLayout.LayoutParams(WRAP_CONTENT, app.dp(48), Gravity.END or Gravity.CENTER_VERTICAL).apply { marginEnd = app.dp(8) })
        }
        val whole = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, app.top, 0, 0)
            addView(this@Shelf.head, LinearLayout.LayoutParams(MATCH_PARENT, app.dp(56)))
            addView(list, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
        addView(whole, MATCH_PARENT, MATCH_PARENT)
        addView(empty, LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.TOP).apply { topMargin = app.top + app.dp(300); marginStart = app.dp(32); marginEnd = app.dp(32) })
        if (kind == Kind.Downloads) app.downloads.onChange = { fill(); card?.refresh() }
        fill()
    }

    override fun leave() {
        if (kind == Kind.Downloads) app.downloads.onChange = {}
        super.leave()
    }

    // What it holds

    fun fill() {
        val text = field.text.toString()
        val entries: List<Entry> = if (kind == Kind.Downloads) files(text) else {
            val said = Core.ask(if (kind == Kind.History) "history" else "bookmarks", "text" to text).optJSONArray("pages")
            (0 until (said?.length() ?: 0)).map { said!!.getJSONObject(it) }.map {
                val bare = it.optString("bare")
                Entry(it.optString("url"), it.optString("title").ifEmpty { bare }, bare, last = it.optLong("last") * 1000)
            }
        }
        val made = ArrayList<Any>()
        var from = Long.MAX_VALUE
        for (one in entries) {
            // History by day, newest first.
            if (kind == Kind.History && one.last < from) {
                from = Calendar.getInstance().apply { timeInMillis = one.last; set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0) }.timeInMillis
                made += Day(day(one.last), from)
            }
            made += one
        }
        items = made
        rows.notifyDataSetChanged()
        clear.isEnabled = entries.isNotEmpty() || text.isNotEmpty()
        clear.alpha = if (clear.isEnabled) 1f else 0.4f
        empty.visibility = if (entries.isEmpty()) VISIBLE else GONE
        empty.text = if (text.isNotEmpty()) Core.fill("Nothing matches “{words}”", "words" to text) else Core.word(kind.none)
    }

    private fun day(at: Long): String = when {
        DateUtils.isToday(at) -> DateUtils.getRelativeTimeSpanString(at, System.currentTimeMillis(), DateUtils.DAY_IN_MILLIS).toString()
        else -> DateUtils.formatDateTime(app, at, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_WEEKDAY)
    }.replaceFirstChar { it.uppercase() }

    private fun drawFilters() {
        filterBox.removeAllViews()
        filterBox.addView(Page.choices(app, listOf(
            "all" to Core.word("All"),
            "active" to Core.word("Active"),
            "done" to Core.word("Completed"),
        ), dlFilter) {
            dlFilter = it
            drawFilters()
            fill()
        })
    }

    private fun files(text: String): List<Entry> {
        val all = Core.ask("downloads").optJSONArray("files") ?: return listOf()
        return (0 until all.length()).map { all.getJSONObject(it) }.mapNotNull {
            val name = it.optString("path")
            val url = it.optString("url")
            if (text.isNotEmpty() && !name.contains(text, true) && !url.contains(text, true)) return@mapNotNull null
            val file = File(app.downloads.folder, name)
            val part = app.downloads.part(name)
            val done = it.optBoolean("done") && file.exists()
            when (dlFilter) {
                "active" -> if (part == null) return@mapNotNull null
                "done" -> if (!done || part != null) return@mapNotNull null
            }
            val state = part?.let { p -> "${(p * 100).toInt()}%" } ?: if (done) android.text.format.Formatter.formatShortFileSize(app, file.length()) else Core.word("Stopped")
            val host = Core.ask("host", "url" to url).optString("text")
            Entry(url, name, listOf(state, host).filter(String::isNotEmpty).joinToString(" · "), name, done)
        }
    }

    // Jñānadvāra: a file is chosen, and its card has what can be done with it.

    private var chosen: String? = null
    private var card: Page? = null

    private fun choose(one: Entry, at: Int) {
        val made = Page(app, { one.title }, true) { page -> about(one.file, page) }
        made.gone = { if (card === made) { card = null; chosen = null; rows.notifyDataSetChanged() } }
        app.card(made)
        card = made
        chosen = one.file
        rows.notifyDataSetChanged()
        list.post { list.smoothScrollToPosition(at) }
    }

    private fun about(name: String, page: Page): List<View> {
        val all = Core.ask("downloads").optJSONArray("files")
        val one = (0 until (all?.length() ?: 0)).map { all!!.getJSONObject(it) }.firstOrNull { it.optString("path") == name }
        if (one == null) { page.post { if (page === card) page.leave() }; return listOf() }   // taken away meanwhile
        val file = File(app.downloads.folder, name)
        val part = app.downloads.part(name)
        val done = part == null && one.optBoolean("done") && file.exists()
        val url = one.optString("url")
        val state = part?.let { "${(it * 100).toInt()}%" } ?: if (done) android.text.format.Formatter.formatShortFileSize(app, file.length()) else Core.word("Stopped")
        val info = arrayListOf(Page.block(app, state, url.ifEmpty { null }))
        if (part != null) info += android.widget.ProgressBar(app, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100; progress = (part * 100).toInt()
            progressTintList = android.content.res.ColorStateList.valueOf(Look.ink)
            setPadding(app.dp(16), 0, app.dp(16), app.dp(8))
        }
        val acts = ArrayList<View>()
        if (done) acts += Row(app, R.drawable.open, Core.word("Open")) { app.downloads.open(name) }
        if (url.isNotEmpty()) acts += Row(app, R.drawable.copy, Core.word("Copy link")) {
            app.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(name, url))
            page.say(Core.word("Copied"))
        }
        if (part == null) acts += Row(app, R.drawable.close, Core.word("Remove from list")) { app.downloads.removeRecordOnly(name) }
        acts += Row(app, R.drawable.trash, Core.word(if (part == null) "Delete" else "Cancel"), destructive = part == null) { app.downloads.remove(name) }
        return listOf(antarjala.phone.card(app, info), antarjala.phone.card(app, acts))
    }

    override fun inset() { getChildAt(0).setPadding(0, app.top, 0, 0) }   // the phone was turned

    override fun spare(side: Int, below: Int) {
        list.clipToPadding = false
        list.setPadding(0, 0, side, below)
    }

    // Taking away, and opening

    private fun forget(vararg what: Pair<String, Any?>) = app.forget(*what) { fill() }

    private fun remove(one: Entry) {
        when (kind) {
            Kind.Downloads -> app.downloads.remove(one.file)
            Kind.Bookmarks -> { Core.ask("bookmark", "url" to one.url, "on" to false); app.newTab.fill() }
            Kind.History -> app.forget("url" to one.url) {}
        }
        fill()
    }

    private fun open(one: Entry) {
        if (kind == Kind.Downloads) { if (one.done) app.downloads.open(one.file); return }
        leave()
        app.load(one.url)
    }

    private fun more(at: View, one: Entry) {
        PopupMenu(app, at).apply {
            if (kind == Kind.Downloads) {
                if (one.done) {
                    menu.add(Core.word("Open")).setOnMenuItemClickListener { app.downloads.open(one.file); true }
                }
                if (one.url.isNotEmpty()) {
                    menu.add(Core.word("Copy link")).setOnMenuItemClickListener {
                        app.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(one.title, one.url))
                        app.note(Core.word("Copied"))
                        true
                    }
                }
                menu.add(Core.word("Remove from list")).setOnMenuItemClickListener {
                    app.downloads.removeRecordOnly(one.file)
                    fill()
                    true
                }
                menu.add(Core.word("Delete")).setOnMenuItemClickListener { remove(one); true }
            } else {
                menu.add(Core.word("Open in a new tab")).setOnMenuItemClickListener { leave(); app.open(one.url, false); true }
                menu.add(Core.word("Open in a private tab")).setOnMenuItemClickListener { leave(); app.open(one.url, true); true }
                menu.add(Core.word("Copy Address")).setOnMenuItemClickListener {
                    app.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(one.title, one.url)); true
                }
                menu.add(Core.word("Add to Home Tiles")).setOnMenuItemClickListener { app.addTile(one.url, one.title); true }
                menu.add(Core.word("Delete")).setOnMenuItemClickListener { remove(one); true }
            }
        }.show()
    }

    /** For the test: the nth from the top. */
    fun remove(n: Int) { items.filterIsInstance<Entry>().getOrNull(n - 1)?.let(::remove) }
    fun pick(n: Int) { items.indexOfFirst { it === items.filterIsInstance<Entry>().getOrNull(n - 1) }.takeIf { it >= 0 }?.let { choose(items[it] as Entry, it + 1) } }
    fun open(n: Int) { items.filterIsInstance<Entry>().getOrNull(n - 1)?.let(::open) }

    // The list

    private inner class Rows : BaseAdapter() {
        override fun getCount() = items.size
        override fun getItem(at: Int) = items[at]
        override fun getItemId(at: Int) = at.toLong()
        override fun getViewTypeCount() = 2
        override fun getItemViewType(at: Int) = if (items[at] is Day) 0 else 1
        override fun isEnabled(at: Int) = items[at] is Entry
        override fun getView(at: Int, was: View?, parent: ViewGroup): View = when (val one = items[at]) {
            is Day -> day(one)
            else -> entry(one as Entry)
        }
    }

    private fun day(one: Day) = LinearLayout(app).apply {
        gravity = Gravity.CENTER_VERTICAL
        setBackgroundColor(Look.ground)
        setPadding(app.dp(16), 0, app.dp(2), 0)
        addView(Look.text(app, one.name, 15f, weight = 600).apply { isAccessibilityHeading = true }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
        addView(ImageButton(app).apply {
            setImageResource(R.drawable.close)
            imageTintList = android.content.res.ColorStateList.valueOf(Look.quiet)
            background = Look.pressable(app, 0, 22)
            contentDescription = Core.word("Delete") + ", " + one.name
            setOnClickListener {
                app.lay(Ask(app, one.name, Core.word("Delete"), true) { forget("from" to one.from / 1000, "to" to (one.from + DateUtils.DAY_IN_MILLIS) / 1000) })
            }
        }, LinearLayout.LayoutParams(app.dp(48), app.dp(48)))
    }

    private fun entry(one: Entry) = LinearLayout(app).apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = app.dp(56)
        setPadding(app.dp(16), app.dp(8), app.dp(16), app.dp(8))
        val on = one.file.isNotEmpty() && one.file == chosen
        background = Look.pressable(app, if (on) Look.wash else 0)
        isSelected = on
        if (kind == Kind.Downloads) addView(Look.icon(app, R.drawable.download), LinearLayout.LayoutParams(app.dp(24), app.dp(24)))
        else addView(Look.chip(app, Core.ask("letter", "title" to one.title, "url" to one.url).optString("text"), Core.ask("host", "url" to one.url).optString("text")))
        val head = LinearLayout(app).apply {
            addView(Look.text(app, one.title, 16f, lines = 1), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            if (kind == Kind.History) addView(Look.text(app, DateFormat.getTimeFormat(app).format(one.last), 13f, Look.quiet),
                LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginStart = app.dp(8) })
        }
        val note = Look.text(app, one.note, 13f, Look.quiet, lines = 1).apply {
            ellipsize = TextUtils.TruncateAt.MIDDLE   // an address on one line, its middle left out
            textDirection = View.TEXT_DIRECTION_LTR
        }
        addView(LinearLayout(app).apply { orientation = LinearLayout.VERTICAL; addView(head); addView(note) },
            LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = app.dp(16) })
        contentDescription = listOf(one.title, one.note).joinToString(", ")
    }
}

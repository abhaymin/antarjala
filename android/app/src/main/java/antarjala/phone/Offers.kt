package antarjala.phone

import android.annotation.SuppressLint
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import antarjala.phone.Look.dp
import org.json.JSONObject

/** What is offered while an address is typed, on a card over the bar: the best next to the field (ios/Offers.swift). */
@SuppressLint("ViewConstructor")
class Offers(private val app: MainActivity) : FrameLayout(app) {
    sealed class Pick { class Tab(val n: Int) : Pick(); class Page(val url: String) : Pick() }
    private val all = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL }
    private val room = ScrollView(app).apply { addView(all) }
    var rows: List<View> = listOf()
        private set
    var titles: List<String> = listOf()
        private set

    /** Light or dark again: the card follows. */
    fun dress() { background = Look.round(app, Look.ground, 16, Look.line, 1) }

    init {
        dress()
        clipToOutline = true
        elevation = app.dp(8).toFloat()
        addView(room, MATCH_PARENT, WRAP_CONTENT)
        visibility = GONE
    }

    /** `whole`: the field has been finished from the best of them, which is then marked. */
    fun show(said: JSONObject, text: String, whole: Boolean, pick: (Pick) -> Unit) {
        val made = ArrayList<Pair<String, View>>()
        val hits = said.optJSONArray("hits")
        for (i in 0 until (hits?.length() ?: 0)) {
            val hit = hits!!.getJSONObject(i)
            val url = hit.optString("url")
            if (url.isEmpty()) continue
            val bare = hit.optString("bare", url)
            val title = hit.optString("title")
            val tab = if (hit.isNull("tab")) null else hit.optInt("tab")
            val end = if (tab != null) Core.word("Switch to tab") else null
            made += title.ifEmpty { bare } to row(Look.chip(app, Core.ask("letter", "title" to title, "url" to url).optString("text"), Core.ask("host", "url" to url).optString("text")),
                title.ifEmpty { bare }, bare, end, i == 0 && whole) { pick(if (tab != null) Pick.Tab(tab) else Pick.Page(url)) }
        }
        said.optJSONObject("search")?.let { search ->
            val url = search.optString("url")
            made += text to row(Look.icon(app, R.drawable.search, Look.quiet), text, search.optString("label"), null, false) { pick(Pick.Page(url)) }
        }
        titles = made.map { it.first }
        rows = made.map { it.second }
        all.removeAllViews()
        // Nearest the bar is the best: below them, or above.
        for (row in if (app.above) rows else rows.reversed()) all.addView(row, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        visibility = if (rows.isEmpty()) GONE else VISIBLE
        room.post { room.scrollTo(0, if (app.above) 0 else all.height) }   // not fullScroll, which takes the focus from the field
    }

    fun hide() { visibility = GONE; titles = listOf(); rows = listOf() }

    private fun row(lead: View, title: String, note: String, end: String?, marked: Boolean, act: () -> Unit) = LinearLayout(app).apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = app.dp(56)
        setPadding(app.dp(16), app.dp(8), app.dp(16), app.dp(8))
        background = Look.pressable(app, if (marked) Look.wash else 0)
        addView(lead, LinearLayout.LayoutParams(app.dp(24), app.dp(24)))
        addView(LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            addView(Look.text(app, title, 16f, lines = 1))
            addView(Look.text(app, note, 13f, Look.quiet, lines = 1).apply { textDirection = View.TEXT_DIRECTION_LTR })
        }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = app.dp(16) })
        if (end != null) addView(Look.text(app, end, 13f, Look.quiet), LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginStart = app.dp(8) })
        contentDescription = listOfNotNull(title, note, end).joinToString(", ")
        setOnClickListener { act() }
    }
}

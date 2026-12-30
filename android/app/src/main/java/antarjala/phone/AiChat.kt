package antarjala.phone

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import antarjala.phone.Look.dp
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

/**
 * Dedicated multi-turn AI chat sheet: persists conversation history across sites,
 * extracts real page text from the active tab, and supports Summarize, Compare tabs,
 * and Tidy tabs with copyable replies.
 */
@SuppressLint("ViewConstructor")
class AiChat(app: MainActivity) : Sheet(app, Core.word("AI Assistant")) {
    data class Turn(val role: String, val content: String, val site: String)

    companion object {
        val turns = ArrayList<Turn>()
    }

    private var scope = "tab"
    private var busy = false
    private val scopeBox = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL }
    private val thread = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL }
    private val feed = ScrollView(app)
    private val input = EditText(app)
    private val sendBtn = Look.text(app, Core.word("Send"), 15f, Look.ground, 600)
    private val statusLine = Look.text(app, "", 13f, Look.quiet)

    override fun inset() { getChildAt(0).setPadding(0, app.top, 0, app.navigation) }   // the phone was turned

    init {
        val enabled = app.prefs.optBoolean("ai_enabled")
        val root = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(0, app.top, 0, app.navigation)
        }
        root.addView(head, LinearLayout.LayoutParams(MATCH_PARENT, app.dp(56)))

        val topArea = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(app.dp(16), app.dp(4), app.dp(16), app.dp(8))
            addView(heading, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = app.dp(10) })
        }

        if (!enabled) {
            val emptyCard = card(app, listOf(
                Page.block(app, Core.word("AI Assistant"), Core.word("Enable AI assistant in Settings › AI & Agent to summarize pages or ask questions.")),
                Row(app, R.drawable.gear, Core.word("Open AI settings")) {
                    leave()
                    app.showSettings()
                },
            ))
            topArea.addView(emptyCard, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(8) })
            root.addView(topArea, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            addView(root, MATCH_PARENT, MATCH_PARENT)
        } else {
            // Active site pill
            val host = currentSiteLabel()
            val sitePill = LinearLayout(app).apply {
                gravity = Gravity.CENTER_VERTICAL
                background = Look.round(app, Look.wash, 12)
                setPadding(app.dp(12), app.dp(6), app.dp(12), app.dp(6))
                addView(Look.icon(app, R.drawable.globe, Look.quiet, 14), LinearLayout.LayoutParams(app.dp(14), app.dp(14)))
                addView(Look.text(app, host, 13f, Look.quiet, lines = 1), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = app.dp(6) })
            }
            topArea.addView(sitePill, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = app.dp(10) })
            topArea.addView(scopeBox, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = app.dp(10) })
            drawScope()

            // Quick-action pill row
            val pills = LinearLayout(app).apply {
                gravity = Gravity.CENTER_VERTICAL
                addView(pill(Core.word("Summarize")) { runSummarize() })
                addView(pill(Core.word("Compare tabs")) { runCompare() }, LinearLayout.LayoutParams(WRAP_CONTENT, app.dp(44)).apply { marginStart = app.dp(8) })
                addView(pill(Core.word("Tidy tabs")) { runTidy() }, LinearLayout.LayoutParams(WRAP_CONTENT, app.dp(44)).apply { marginStart = app.dp(8) })
                addView(pill(Core.word("Clear")) {
                    turns.clear()
                    renderThread()
                }, LinearLayout.LayoutParams(WRAP_CONTENT, app.dp(44)).apply { marginStart = app.dp(8) })
            }
            topArea.addView(HorizontalScrollView(app).apply {
                isHorizontalScrollBarEnabled = false
                addView(pills)
            }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            topArea.addView(statusLine, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(6) })
            statusLine.visibility = View.GONE
            root.addView(topArea, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))

            // Hairline
            root.addView(View(app).apply { setBackgroundColor(Look.line) }, LinearLayout.LayoutParams(MATCH_PARENT, 1))

            // Message feed
            thread.setPadding(app.dp(16), app.dp(12), app.dp(16), app.dp(12))
            feed.addView(thread, MATCH_PARENT, WRAP_CONTENT)
            root.addView(feed, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))

            // Composer bar
            root.addView(View(app).apply { setBackgroundColor(Look.line) }, LinearLayout.LayoutParams(MATCH_PARENT, 1))
            val composer = LinearLayout(app).apply {
                gravity = Gravity.CENTER_VERTICAL
                setPadding(app.dp(12), app.dp(8), app.dp(12), app.dp(8))
                input.apply {
                    hint = Core.word("Ask about this page…")
                    setTextColor(Look.ink)
                    setHintTextColor(Look.quiet)
                    textSize = 15f
                    background = Look.round(app, Look.wash, 16)
                    setPadding(app.dp(14), app.dp(8), app.dp(14), app.dp(8))
                    minHeight = app.dp(44)
                    maxLines = 4
                    inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
                    imeOptions = EditorInfo.IME_ACTION_SEND
                    setOnEditorActionListener { _, actionId, _ ->
                        if (actionId == EditorInfo.IME_ACTION_SEND) {
                            sendQuestion()
                            true
                        } else false
                    }
                }
                sendBtn.apply {
                    gravity = Gravity.CENTER
                    background = Look.round(app, Look.ink, 14)
                    setPadding(app.dp(16), 0, app.dp(16), 0)
                    minHeight = app.dp(44)
                    setOnClickListener { sendQuestion() }
                }
                addView(input, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
                addView(sendBtn, LinearLayout.LayoutParams(WRAP_CONTENT, app.dp(44)).apply { marginStart = app.dp(8) })
            }
            root.addView(composer, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(root, MATCH_PARENT, MATCH_PARENT)
            renderThread()
        }
    }

    private fun currentSiteLabel(): String {
        val url = app.front.url
        if (url.isEmpty()) return Core.word("New tab")
        return Core.ask("host", "url" to url).optString("text").removePrefix("www.").ifEmpty { Core.word("New tab") }
    }

    private fun drawScope() {
        scopeBox.removeAllViews()
        scopeBox.addView(Page.choices(app, listOf(
            "tab" to Core.word("This tab"),
            "all" to Core.word("All open tabs"),
        ), scope) {
            scope = it
            drawScope()
        })
    }

    private fun pill(text: String, onClick: () -> Unit): TextView = Look.text(app, text, 13f, Look.ink, 500).apply {
        gravity = Gravity.CENTER
        minHeight = app.dp(44)
        setPadding(app.dp(14), 0, app.dp(14), 0)
        background = Look.pressable(app, Look.wash, 14)
        setOnClickListener { onClick() }
    }

    private fun setBusy(on: Boolean, label: String = "") {
        busy = on
        sendBtn.isEnabled = !on
        sendBtn.alpha = if (on) 0.45f else 1f
        statusLine.visibility = if (on || label.isNotEmpty()) View.VISIBLE else View.GONE
        statusLine.text = if (on) Core.word("Thinking…") else label
    }

    private fun renderThread() {
        thread.removeAllViews()
        if (turns.isEmpty()) {
            thread.addView(Look.text(app, Core.word("Ask about this page…"), 14f, Look.quiet).apply {
                gravity = Gravity.CENTER
                setPadding(app.dp(16), app.dp(48), app.dp(16), app.dp(48))
            })
            return
        }
        turns.forEachIndexed { idx, t ->
            val isUser = t.role == "user"
            val bubble = LinearLayout(app).apply {
                orientation = LinearLayout.VERTICAL
                background = Look.round(app, if (isUser) Look.wash else Look.card, 14)
                setPadding(app.dp(14), app.dp(10), app.dp(14), app.dp(10))
                if (t.site.isNotEmpty()) {
                    addView(Look.text(app, t.site, 11f, Look.quiet))
                }
                addView(Look.text(app, t.content, 15f, Look.ink).apply {
                    if (t.site.isNotEmpty()) setPadding(0, app.dp(2), 0, 0)
                })
                if (!isUser) {
                    setOnClickListener {
                        val cm = app.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                        cm.setPrimaryClip(ClipData.newPlainText("AI", t.content))
                        Note.show(app, Core.word("Copied"), this@AiChat, app.navigation + app.dp(56))
                    }
                }
            }
            val row = FrameLayout(app)
            val lp = FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, if (isUser) Gravity.END else Gravity.START)
            if (isUser) lp.marginStart = app.dp(48) else lp.marginEnd = app.dp(32)
            row.addView(bubble, lp)
            thread.addView(row, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
                if (idx > 0) topMargin = app.dp(10)
            })
        }
        feed.post { feed.fullScroll(View.FOCUS_DOWN) }
    }

    private fun extractActivePage(then: (String, String, String) -> Unit) {
        val view = app.page
        if (view == null || app.front.url.isEmpty()) {
            then(app.front.title, app.front.url, "")
            return
        }
        view.evaluateJavascript("JSON.stringify({title:document.title,url:location.href,text:(document.body&&document.body.innerText||'').slice(0,24000)})") { said ->
            val got = runCatching { JSONObject(JSONTokener(said).nextValue() as String) }.getOrNull()
            val title = got?.optString("title").orEmpty().ifEmpty { app.front.title }
            val url = got?.optString("url").orEmpty().ifEmpty { app.front.url }
            val text = got?.optString("text").orEmpty()
            then(title, url, text)
        }
    }

    private fun pagesJson(activeTitle: String, activeUrl: String, activeText: String, forceAll: Boolean = false): JSONArray {
        val arr = JSONArray()
        if (forceAll || scope == "all") {
            app.tabs.filter { !it.secret && (it.url.startsWith("http://") || it.url.startsWith("https://")) }.forEach { t ->
                val isFront = t.url == activeUrl || t === app.front
                arr.put(JSONObject().put("title", if (isFront) activeTitle else t.title)
                    .put("url", if (isFront) activeUrl else t.url)
                    .put("text", if (isFront) activeText else "${t.title}\n${t.url}"))
            }
        } else if (activeUrl.startsWith("http://") || activeUrl.startsWith("https://")) {
            arr.put(JSONObject().put("title", activeTitle).put("url", activeUrl).put("text", activeText))
        }
        return arr
    }

    private fun historyJson(): JSONArray {
        val arr = JSONArray()
        turns.takeLast(12).forEach {
            arr.put(JSONObject().put("role", it.role).put("content", it.content).put("site", it.site))
        }
        return arr
    }

    private fun sendQuestion() {
        if (busy) return
        val q = input.text.toString().trim()
        if (q.isEmpty()) return
        input.setText("")
        val site = currentSiteLabel()
        val hist = historyJson()
        turns += Turn("user", q, site)
        renderThread()
        setBusy(true)
        extractActivePage { title, url, text ->
            val pages = pagesJson(title, url, text)
            Thread {
                val r = Core.ask("ai_ask", "question" to q, "history" to hist, "pages" to pages)
                app.runOnUiThread {
                    val reply = if (r.has("answer")) r.optString("answer") else r.optString("error", "Error")
                    turns += Turn("assistant", reply, site)
                    setBusy(false, if (r.has("error")) reply else "")
                    renderThread()
                }
            }.start()
        }
    }

    private fun runSummarize() {
        if (busy) return
        if (app.front.url.isEmpty()) {
            Note.show(app, Core.word("No open web tabs to tidy"), this, app.navigation + app.dp(56))
            return
        }
        val site = currentSiteLabel()
        turns += Turn("user", Core.word("Summarize page"), site)
        renderThread()
        setBusy(true)
        extractActivePage { title, url, text ->
            Thread {
                val r = Core.ask("ai_summarize", "title" to title, "url" to url, "text" to text)
                app.runOnUiThread {
                    val reply = if (r.has("answer")) r.optString("answer") else r.optString("error", "Error")
                    turns += Turn("assistant", reply, site)
                    setBusy(false)
                    renderThread()
                }
            }.start()
        }
    }

    private fun runCompare() {
        if (busy) return
        val site = Core.word("All open tabs")
        turns += Turn("user", Core.word("Compare tabs"), site)
        renderThread()
        setBusy(true)
        extractActivePage { title, url, text ->
            val pages = pagesJson(title, url, text, forceAll = true)
            if (pages.length() == 0) {
                setBusy(false)
                turns += Turn("assistant", Core.word("No open web tabs to tidy"), site)
                renderThread()
                return@extractActivePage
            }
            Thread {
                val r = Core.ask("ai_compare", "pages" to pages)
                app.runOnUiThread {
                    val reply = if (r.has("answer")) r.optString("answer") else r.optString("error", "Error")
                    turns += Turn("assistant", reply, site)
                    setBusy(false)
                    renderThread()
                }
            }.start()
        }
    }

    private fun runTidy() {
        if (busy) return
        val tabArr = JSONArray()
        app.tabs.filter { !it.secret && (it.url.startsWith("http://") || it.url.startsWith("https://")) }.forEachIndexed { idx, t ->
            tabArr.put(JSONObject().put("id", idx + 1).put("title", t.title).put("url", t.url))
        }
        if (tabArr.length() == 0) {
            Note.show(app, Core.word("No open web tabs to tidy"), this, app.navigation + app.dp(56))
            return
        }
        val site = Core.word("All open tabs")
        turns += Turn("user", Core.word("Tidy tabs"), site)
        renderThread()
        setBusy(true)
        Thread {
            val r = Core.ask("ai_tidy_tabs", "tabs" to tabArr)
            app.runOnUiThread {
                val sugs = r.optJSONArray("suggestions")
                val msg = if (sugs != null) {
                    (0 until sugs.length()).joinToString("\n") { i ->
                        val s = sugs.getJSONObject(i)
                        "• ${s.optString("group")}: ${s.optString("clean_title")}"
                    }.ifEmpty { Core.word("No open web tabs to tidy") }
                } else {
                    r.optString("error", "Error")
                }
                turns += Turn("assistant", msg, site)
                setBusy(false)
                renderThread()
            }
        }.start()
    }
}

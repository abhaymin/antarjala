package antarjala.phone

import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.View

/**
 * Plays tools/selftest/phone.test, the desktop's script language (src/selftest.rs) with a phone's steps.
 * What the app cannot do to itself it asks of run-android.sh through the log: touches, keys, pictures, a kill.
 * A check is asked again until it holds, or a minute and a half is up (the first page after an install waits for WebKit to unpack).
 */
class Script(first: MainActivity, script: String) {
    // A new language makes the screen again; the test goes on with the new one.
    private val app: MainActivity = first
        get() = MainActivity.shown ?: field
    // What Jñānadvāra's own layout does not have lies between "# not with the door" and "# with either".
    private val steps = script.let { if (Look.door) it.replace(Regex("(?s)# not with the door.*?# with either"), "") else it }
        .lines().map(String::trim).filter { it.isNotEmpty() && !it.startsWith("#") }.iterator()
    private val later = Handler(Looper.getMainLooper())
    private var passed = 0
    private var failed = 0

    private fun say(line: String) = Log.i("AntarjalaTest", line)

    fun run() {
        if (!steps.hasNext()) return say("DONE $passed passed, $failed failed").let {}
        val step = steps.next()
        val (verb, rest) = (step.split(" ", limit = 2) + "").let { it[0] to it[1] }
        fun then(ms: Long) = later.postDelayed(::run, ms)
        when (verb) {
            "wait" -> then(rest.toLong())
            "tap" -> if (rest == "away") { app.stopEditing(); then(1000) } else {   // as the iPhone's: the keyboard and what it offered go
                val part: android.view.View = when (rest) {
                    "field" -> if (app.field.isShown) app.field else app.newTab.asks ?: app.field
                    "door" -> app.door; "forward" -> app.ahead
                    "reload" -> app.reload; "back" -> app.back; "tabs" -> app.count; "menu" -> app.menu
                    "new" -> app.grid.plus; "done" -> app.grid.done; "regular" -> app.grid.regular; "private" -> app.grid.secretly
                    "strip" -> app.strip
                    else -> app.page ?: app.newTab
                }
                // Not while the bar still moves with the keyboard: the touch would land where it was.
                fun touch(tries: Int) {
                    if (tries > 0 && keyboard().let { it != "on" && it != "off" }) return later.postDelayed({ touch(tries - 1) }, 100).let {}
                    val at = IntArray(2).also(part::getLocationOnScreen)
                    say("TAP ${at[0] + part.width / 2} ${at[1] + part.height / 2}")
                    then(1500)
                }
                touch(30)
            }
            "type" -> { say("TYPE $rest"); then(1500) }
            "press" -> { say("KEY $rest"); then(1000) }
            "mark" -> { say("MARK $rest"); then(4000) }
            // As the iPhone's: once, or until it is given up (three times in a minute).
            "kill" -> {
                fun one(left: Int) {
                    if (left == 0 || app.front.died) return then(0).let {}
                    say("KILL $rest")
                    later.postDelayed({ one(left - 1) }, 2500)
                }
                one(if (rest == "once") 1 else 3)
            }
            "shield" -> { app.content?.setFilter(if (rest == "on") app.filter else null); app.page?.reload(); then(1000) }
            "js" -> rest.split(" => ", limit = 2).let { (ask, want) ->
                check(step) { has -> app.page?.evaluateJavascript("String($ask)") { has(it, it.contains(want)) } ?: has("no page", false) }
            }
            // The nth picture of the grid, on the side shown.
            "open", "close" -> {
                app.tabs.filter { it.secret == app.grid.secret }.getOrNull(rest.toInt() - 1)?.let {
                    if (verb == "open") { app.bring(it); app.showGrid(false) } else app.close(it)
                }
                then(1000)
            }
            // What is pressed by its name, on whatever is in front: a row, a choice, the answer in a question.
            // A touch sent through adb can be slow to arrive: what it opens is waited for, a little.
            "choose" -> {
                fun look(tries: Int) {
                    val all = controls()
                    val one = all.firstOrNull { name(it) == rest }
                    when {
                        one != null -> { one.performClick(); then(1200) }
                        tries > 0 -> later.postDelayed({ look(tries - 1) }, 250)
                        else -> { failed++; say("FAIL $step (there is: ${all.mapNotNull(::name).joinToString(" | ")})"); then(1200) }
                    }
                }
                look(12)
            }
            // A message as the sign-in script posts it: a page has no way to.
            "vault" -> { app.front?.let { app.vault.onFormMessage(it, rest) }; then(500) }
            // The phone on its side, or upright.
            "turn" -> {
                app.requestedOrientation = if (rest == "side") android.content.pm.ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE else android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                then(2000)
            }
            // Jñānadvāra's: the nth of the downloads chosen, a login kept, and a line of the list pressed while a card is open.
            "pick" -> { (app.layers.filterIsInstance<Shelf>().lastOrNull())?.pick(rest.toInt()); then(1000) }
            "login" -> rest.split(" | ").let { (url, user, pass) ->
                Thread {
                    Core.ask("vault_save", "url" to url, "name" to "", "user" to user, "pass" to pass, "totp" to "", "notes" to "")
                    app.runOnUiThread { then(500) }
                }.let { app.vault.listPage(); it.start() }   // the list opens the vault, or begins it
            }
            "under" -> {
                val list = app.layers.filterIsInstance<Page>().lastOrNull { !it.low }
                controls(list ?: app.dock).firstOrNull { name(it) == rest }?.performClick() ?: run { failed++; say("FAIL $step (not there)") }
                then(1200)
            }
            "look" -> { (app.layers.lastOrNull() as? Shelf)?.field?.setText(rest); then(500) }
            "entry" -> { (app.layers.lastOrNull() as? Shelf)?.open(rest.toInt()); then(1200) }
            "remove" -> { (app.layers.lastOrNull() as? Shelf)?.remove(rest.toInt()); then(800) }
            "offer" -> { app.offers.rows.getOrNull(rest.toInt() - 1)?.performClick(); then(1000) }
            "letters" -> {
                fun one(i: Int) {
                    if (i == rest.length) return then(300).let {}
                    app.field.text.replace(app.field.selectionStart, app.field.selectionEnd, rest[i].toString())
                    later.postDelayed({ one(i + 1) }, 150)
                }
                one(0)
            }
            // As a finger would, so many points in ten steps, up with a minus; the bar is told each.
            "scroll" -> {
                val by = rest.toInt() / 10
                fun step(i: Int) {
                    if (i == 10) return then(500).let {}
                    val page = app.page ?: return then(0).let {}
                    page.evaluateJavascript("scrollBy(0, $by); var e = document.scrollingElement || document.documentElement; scrollY + ' ' + (e.scrollHeight - innerHeight)") { said ->
                        later.post {
                            val (y, end) = said.trim('"').split(' ').map { it.toDoubleOrNull()?.toInt() ?: 0 } + listOf(0, 0)
                            app.moved(y, end)
                            later.postDelayed({ step(i + 1) }, 16)
                        }
                    }
                }
                step(0)
            }
            "set" -> {
                val (name, value) = rest.split(" ", limit = 2)
                app.set(name, when (value) { "on" -> true; "off" -> false; else -> value })
                then(500)
            }
            "speak" -> { Speech.choose(app, if (rest == "-") null else rest); then(4000) }
            "fill" -> {   // the fields of a question, with | between
                (app.layers.lastOrNull().let { (it as? Ask)?.boxes ?: (it as? Passkeys.Card)?.run { listOf(box) } })?.zip(rest.split(" | "))?.forEach { (box, text) -> box.setText(text) }
                then(300)
            }
            // A picture of one's own, made here: bands of blue, light or dark.
            "picture" -> {
                val made = android.graphics.Bitmap.createBitmap(900, 1600, android.graphics.Bitmap.Config.ARGB_8888)
                val paint = android.graphics.Canvas(made)
                for (i in 0 until 40) paint.drawRect(0f, i * 40f, 900f, i * 40f + 40, android.graphics.Paint().apply {
                    color = android.graphics.Color.HSVToColor(floatArrayOf((0.55f + i / 200f) * 360, 0.5f, if (rest == "dark") 0.3f else 0.95f))
                })
                app.hang(java.io.ByteArrayOutputStream().also { made.compress(android.graphics.Bitmap.CompressFormat.JPEG, 80, it) }.toByteArray())
                then(500)
            }
            "site" -> { Core.ask("add tile", "text" to rest); app.newTab.fill(); then(300) }
            "expect" -> check(step) { has ->
                val (what, want) = (rest.split(" ", limit = 2) + "").let { it[0] to it[1] }
                val is_ = when (what) {
                    "url" -> app.url
                    "bar", "ends" -> app.field.text.toString()
                    "editing" -> if (app.field.isFocused) "on" else "off"
                    "keyboard" -> keyboard()
                    "selected" -> app.field.run { text.substring(selectionStart, selectionEnd) }
                    "heard" -> app.heard.joinToString(",")
                    "reload" -> if (app.reload.isShown) "on" else "off"
                    "back" -> if (app.back.isEnabled) "on" else "off"
                    "line" -> if (app.line.alpha > 0f) "on" else "off"
                    "shield" -> if (app.filter != null) "ready" else "none"
                    "core" -> Core.word(want)
                    "grid" -> if (app.grid.visibility == View.VISIBLE) "on" else "off"
                    "secret" -> if (app.front.secret) "on" else "off"
                    "tabs" -> "${app.tabs.count { !it.secret }},${app.tabs.count { it.secret }}"
                    "count" -> app.count.text.toString()
                    "tiles" -> app.newTab.names
                    "live" -> app.tabs.count { it.view != null }.toString()
                    "title" -> app.front.name
                    "saved" -> Core.ask("tabs").optJSONArray("tabs")?.let { all ->
                        (0 until all.length()).joinToString(",") { all.getJSONObject(it).optString("url").substringAfter('#', "-").ifEmpty { "-" } }
                    } ?: ""
                    "pref" -> want.substringBefore(' ').let { name -> "$name ${app.prefs.opt(name)?.toString() ?: "-"}" }
                    "wall" -> app.newTab.backdrop.wearing.let { if (it.startsWith(want)) want else it }
                    "page" -> if (app.edge.visibility == View.VISIBLE || Look.door && app.front.blank && app.prefs.optBoolean("page_card", true)) "card" else "edge"
                    "screen" -> when (val top = app.layers.lastOrNull()) { null -> "page"; is Menu -> "menu"; is Sheet -> top.heading.text.toString(); else -> "question" }
                    "entries" -> (app.layers.lastOrNull() as? Shelf)?.names?.joinToString(",") ?: "no list"
                    "on" -> controls().filterIsInstance<Row>().filter { it.toggle?.on == true || it.isSelected }.joinToString(",") { it.title }
                    "offers" -> if (app.offers.visibility == View.VISIBLE) app.offers.titles.joinToString(",") else "off"
                    "small" -> if (app.small) "on" else "off"
                    "note" -> Note.said
                    "pressable" -> if (controls().any { name(it) == want }) want else "not there"
                    "pressable-not" -> if (controls().none { name(it) == want }) want else "it is there"
                    "passkey", "passkey-has" -> (app.layers.lastOrNull() as? Passkeys.Card)?.run { "$asks ${if (box.isShown) "[password] " else ""}$says".trim() } ?: "no card"
                    "room" -> Measure.room(app.layers.lastOrNull() ?: app.dock)
                    "place" -> Measure.place(app)
                    "mirrored" -> if (app.menu.layoutDirection == View.LAYOUT_DIRECTION_RTL) "on" else "off"
                    "ahead" -> if (app.ahead.isEnabled) "on" else "off"
                    "address" -> if (app.dock.isShown) "on" else "off"
                    "low" -> (app.layers.lastOrNull() as? Page)?.takeIf { it.low }?.heading?.text?.toString() ?: "none"
                    else -> "no such check"
                }
                has(is_, when (what) { "url", "passkey-has" -> is_.contains(want); "ends" -> is_.endsWith(want) && is_.startsWith("…"); else -> is_ == want })
            }
            else -> { failed++; say("FAIL $step (no such step)"); then(0) }
        }
    }

    /** On once it takes room and the bar stands on it, off once it takes none and the bar is back in its place. */
    private fun keyboard(): String {
        val tall = app.field.rootWindowInsets?.getInsets(android.view.WindowInsets.Type.ime())?.bottom ?: 0
        val below = app.bar.rootView.height - IntArray(2).also(app.bar::getLocationInWindow)[1] - app.bar.height
        if (app.above) return if (tall > 0) "on" else "off"   // nothing moves with it
        return if (tall > 0 && below == tall) "on" else if (tall == 0 && app.dock.translationY == 0f) "off" else "$tall high, bar $below up"
    }

    /** What can be pressed on whatever is in front, in order. */
    private fun controls(from: View = app.layers.lastOrNull() ?: app.window.decorView): List<View> {
        val found = ArrayList<View>()
        fun walk(v: View) {
            if (v.visibility != View.VISIBLE) return
            if (v.isClickable && v.isEnabled && name(v) != null) found += v
            if (v is android.view.ViewGroup) for (i in 0 until v.childCount) walk(v.getChildAt(i))
        }
        walk(from)
        return found
    }

    private fun name(v: View): String? = (v as? Row)?.title ?: v.contentDescription?.toString() ?: (v as? android.widget.TextView)?.text?.toString()?.takeIf { it.isNotEmpty() }

    private fun check(step: String, until: Long = System.currentTimeMillis() + 90_000, ask: ((String, Boolean) -> Unit) -> Unit) {
        var answered = false
        fun end(is_: String, ok: Boolean) {
            if (answered) return
            answered = true
            if (!ok && System.currentTimeMillis() < until) {
                later.postDelayed({ check(step, until, ask) }, 250)
                return
            }
            if (ok) passed++ else failed++
            say(if (ok) "PASS $step" else "FAIL $step (it is: $is_)")
            run()
        }
        later.postDelayed({ end("no answer", false) }, 5000)   // a page that never answers
        ask(::end)
    }
}

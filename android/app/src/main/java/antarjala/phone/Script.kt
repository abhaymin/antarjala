package antarjala.phone

import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.View

/**
 * Plays tools/selftest/phone.test, the desktop's script language (src/selftest.rs) with a phone's steps.
 * What the app cannot do to itself it asks of run-android.sh through the log: touches, keys, pictures, a kill.
 * A check is asked again until it holds, or a minute is up (the first page after an install waits for WebKit to unpack).
 */
class Script(private val app: MainActivity, script: String) {
    private val steps = script.lines().map(String::trim).filter { it.isNotEmpty() && !it.startsWith("#") }.iterator()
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
            "tap" -> {
                val part = when (rest) { "field" -> app.field; "reload" -> app.reload; "back" -> app.back; else -> app.page }
                val at = IntArray(2).also(part::getLocationOnScreen)
                say("TAP ${at[0] + part.width / 2} ${at[1] + part.height / 2}")
                then(1500)
            }
            "type" -> { say("TYPE $rest"); then(1500) }
            "press" -> { say("KEY $rest"); then(1000) }
            "mark" -> { say("MARK $rest"); then(4000) }
            "kill" -> { say("KILL $rest"); then(1000) }
            "shield" -> { app.content.setFilter(if (rest == "on") app.filter else null); app.page.reload(); then(1000) }
            "js" -> rest.split(" => ", limit = 2).let { (ask, want) ->
                check(step) { has -> app.page.evaluateJavascript(ask) { has(it, it.contains(want)) } }
            }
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
                    else -> "no such check"
                }
                has(is_, when (what) { "url" -> is_.contains(want); "ends" -> is_.endsWith(want) && is_.startsWith("…"); else -> is_ == want })
            }
            else -> { failed++; say("FAIL $step (no such step)"); then(0) }
        }
    }

    /** On once it takes room and the bar stands on it, off once it takes none and the bar is back in its place. */
    private fun keyboard(): String {
        val tall = app.field.rootWindowInsets.getInsets(android.view.WindowInsets.Type.ime()).bottom
        val below = app.bar.rootView.height - IntArray(2).also(app.bar::getLocationInWindow)[1] - app.bar.height
        return if (tall > 0 && below == tall) "on" else if (tall == 0 && app.bar.translationY == 0f) "off" else "$tall high, bar $below up"
    }

    private fun check(step: String, until: Long = System.currentTimeMillis() + 60_000, ask: ((String, Boolean) -> Unit) -> Unit) {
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

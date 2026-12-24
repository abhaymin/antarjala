package antarjala.phone

import android.annotation.SuppressLint
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.inputmethod.EditorInfo
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import antarjala.phone.Look.dp
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

/**
 * Passkeys kept in Bitwarden: shared/passkeys.js asks, the core decides and signs (core/src/passkey.rs), and here
 * the person is asked. Nothing a page says is believed: who it is, the engine says, and the page is only answered
 * where its own `location` says the same.
 */
class Passkeys(private val app: MainActivity) {
    private class Code(val tab: Tab, val text: String, val url: String)
    class Asked(val tab: Tab, val n: Long, val kind: String, val url: String, val options: JSONObject) {
        var fail = "NotAllowedError"
        var busy = true
        var card: Card? = null
    }

    private val main = Handler(Looper.getMainLooper())
    private var code: Code? = null
    private var now: Asked? = null

    private val free get() = !app.prefs.optBoolean("passkey_password", true)

    /** What a page's passkey script says. */
    fun hear(tab: Tab, said: String) {
        val m = runCatching { JSONObject(said) }.getOrNull() ?: return
        val n = m.optLong("id")
        when (m.optString("kind")) {
            // Which of the page's frames spoke isn't known, so the top one is asked: only it hears the code.
            "hello" -> {
                val one = Code(tab, UUID.randomUUID().toString(), tab.loaded)
                code = one
                app.vault.tell(tab, one.url, "window.__searchPasskey && window.__searchPasskey($n, { send: '${one.text}' })")
            }
            // Once it is being saved it is done; the page just hears no more of it.
            "cancel" -> if (now?.tab === tab && now?.n == n) gone(tab)
            "create", "get" -> {
                val one = code?.takeIf { it.tab === tab && it.text == m.optString("code") } ?: return
                code = null
                val ask = Asked(tab, n, m.optString("kind"), one.url, m.optJSONObject("options") ?: JSONObject())
                // Only a page in front asks, and not while another's is being answered.
                if (app.prefs.optString("passwords") != "bitwarden" || now?.busy == true) return refuse(ask, ask.fail)
                decline()
                if (!app.reads(tab)) return refuse(ask, ask.fail)
                now = ask
                look(ask)
            }
        }
    }

    fun of(tab: Tab) = now?.tab === tab

    /** The person's no, or the page is no longer the one in front. */
    fun decline() { now?.let { put(it); refuse(it, it.fail) } }

    /** The page went, or gave up. */
    fun gone(tab: Tab) {
        if (code?.tab === tab) code = null
        now?.takeIf { it.tab === tab }?.let(::put)
    }

    private fun put(ask: Asked) {
        now = null
        ask.card?.let(app::away)
    }

    private fun reply(ask: Asked, said: JSONObject) =
        app.vault.tell(ask.tab, ask.url, "window.__searchPasskey && window.__searchPasskey(${ask.n}, $said)")

    private fun refuse(ask: Asked, name: String) = reply(ask, JSONObject().put("error", JSONObject().put("name", name)
        .put("message", if (name == "InvalidStateError") "There is a passkey for this account already." else "The request was not allowed.")))

    private fun work(ask: Asked, what: () -> JSONObject, then: (JSONObject) -> Unit) {
        ask.busy = true
        Thread {
            val said = runCatching(what).getOrElse { JSONObject().put("error", it.toString()) }
            main.post { if (now === ask) { ask.busy = false; then(said) } }
        }.start()
    }

    private fun core(ask: Asked, op: String, vararg with: Pair<String, Any?>) = Core.ask(op, "kind" to ask.kind, "url" to ask.url,
        "options" to ask.options, "free" to free, "key" to (if (free) app.vault.passkeyKey() else null), *with)

    private fun look(ask: Asked) = work(ask, { core(ask, "passkey_ask") }) { said ->
        when {
            said.has("error") -> { put(ask); reply(ask, said) }
            ask.card == null && !app.reads(ask.tab) -> decline()
            else -> {
                ask.fail = said.optString("fail", ask.fail)
                val card = ask.card ?: Card(ask).also { ask.card = it; app.lay(it) }
                card.show(said)
            }
        }
    }

    private fun unlock(ask: Asked, password: String) {
        ask.card?.say(Core.word("Checking…"))
        work(ask, { Core.ask("vault_unlock", "keeper" to "bitwarden", "password" to password) }) { said ->
            if (said.optBoolean("ok")) { app.vault.opened(); look(ask) } else ask.card?.say("Bitwarden: ${said.optString("error")}")
        }
    }

    private fun yes(ask: Asked, choice: String) = work(ask, { core(ask, "passkey_answer", "choice" to choice) }) { said ->
        val no = said.optJSONObject("error")
        when {
            no == null && said.has("ok") -> {
                put(ask)
                reply(ask, said)
                if (ask.kind == "create") app.note(Core.fill("Saved to {name}", "name" to "Bitwarden"))
            }
            // Locked meanwhile, or the master password is wanted after all: asked again.
            no?.optString("message") == "locked" -> look(ask)
            else -> {
                put(ask)
                refuse(ask, no?.optString("name") ?: ask.fail)
                app.note("Bitwarden: ${no?.optString("message") ?: said.optString("error")}")
            }
        }
    }

    /** The question over the page, as [Ask] looks; what it says changes as it goes on. */
    @SuppressLint("ViewConstructor")
    inner class Card(private val ask: Asked) : FrameLayout(app), Layer {
        private val title = Look.text(app, "", 18f, weight = 600)
        private val note = Look.text(app, "", 15f, Look.quiet).apply { visibility = GONE; accessibilityLiveRegion = ACCESSIBILITY_LIVE_REGION_POLITE }
        val box = Ask.field(app, Core.word("Master password"), "", true)
        private val accounts = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL }
        private val ends = LinearLayout(app).apply { gravity = Gravity.END }
        val asks: String get() = title.text.toString()
        val says: String get() = note.text.toString()

        init {
            setBackgroundColor(0x66000000)
            isClickable = true
            setOnClickListener { leave() }
            box.imeOptions = EditorInfo.IME_ACTION_GO
            box.setOnEditorActionListener { _, _, _ -> go(); true }
            val all = LinearLayout(app).apply {
                orientation = LinearLayout.VERTICAL
                setPadding(app.dp(24), app.dp(24), app.dp(16), app.dp(12))
                fun put(v: View, above: Int) = addView(v, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(above); marginEnd = app.dp(8) })
                put(title, 0); put(box, 12); put(note, 8); put(accounts, 12); put(ends, 8)
            }
            addView(ScrollView(app).apply { background = Look.round(app, Look.ground, 24); isClickable = true; addView(all) },
                LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.CENTER).apply { setMargins(app.dp(32), app.dp(48), app.dp(32), app.dp(48)) })
        }

        fun say(text: String) { note.text = text; note.visibility = if (text.isEmpty()) GONE else VISIBLE }

        fun show(said: JSONObject) {
            val with = said.optJSONObject("with") ?: JSONObject()
            title.text = Core.fill(said.optString("text"), "site" to with.optString("site"), "who" to with.optString("who"))
            say("")
            val choices = said.optJSONArray("choices") ?: JSONArray()
            box.visibility = if (said.optBoolean("password")) VISIBLE else GONE
            accounts.removeAllViews()
            ends.removeAllViews()
            ends.addView(Ask.answer(app, Core.word(if (choices.length() == 0) "Close" else "Not now"), Look.ink) { leave() })
            for (i in 0 until choices.length()) {
                val choice = choices.getJSONObject(i)
                val id = choice.optString("id")
                // One is an answer, in the language in use; of several, each is an account's name as it is.
                if (choices.length() == 1) ends.addView(Ask.answer(app, Core.word(choice.optString("label")), Look.ink) { press(id) })
                else accounts.addView(Ask.answer(app, choice.optString("label"), Look.ink) { press(id) }.apply {
                    gravity = Gravity.CENTER_VERTICAL or Gravity.START
                    background = Look.pressable(app, Look.wash, 12)
                }, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { if (i > 0) topMargin = app.dp(8) })
            }
            accounts.visibility = if (choices.length() > 1) VISIBLE else GONE
            if (box.visibility == VISIBLE) { box.requestFocus(); box.post { app.window.insetsController?.show(WindowInsets.Type.ime()) } } else { app.stopEditing(); requestFocus() }
        }

        private fun go() {
            val typed = box.text.toString()
            if (ask.busy || typed.isEmpty()) return
            box.text.clear()
            unlock(ask, typed)
        }

        private fun press(id: String) { if (box.visibility == VISIBLE) go() else if (!ask.busy) yes(ask, id) }

        override fun leave() { if (now === ask) decline() else app.away(this) }
    }
}

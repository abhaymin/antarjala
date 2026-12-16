package antarjala.phone

import android.content.Intent
import android.net.Uri
import android.view.View
import antarjala.phone.Look.dp
import org.json.JSONObject

/** The screens of Settings, with the desktop's words where it has them, as the iPhone's (ios/Settings.swift). */
class Settings(private val app: MainActivity) {
    private val prefs: JSONObject get() = app.prefs

    fun open() = app.lay(home())

    /** After a change of language the screen is made again; Settings comes back where it was, at Language. */
    fun reopen() { app.lay(home()); app.lay(language()) }

    private fun go(page: () -> Page): (Row) -> Unit = { app.lay(page()) }

    private fun home() = Page(app, { Core.word("Settings") }) {
        listOf(card(app, listOf(
            Row(app, R.drawable.pen, Core.word("Appearance"), end = Row.End.Chevron, act = go(::looks)),
            Row(app, R.drawable.globe, Core.word("Language"), end = Row.End.Chevron, act = go(::language)),
            Row(app, R.drawable.find, Core.word("Search"), end = Row.End.Chevron, act = go(::search)),
            Row(app, R.drawable.shield, Core.word("Privacy"), end = Row.End.Chevron, act = go(::privacy)),
            Row(app, R.drawable.key, Core.word("Passwords"), end = Row.End.Chevron, act = go(::passwords)),
            Row(app, R.drawable.info, Core.word("About"), end = Row.End.Chevron, act = go(::about)),
        )))
    }

    private fun set(name: String, value: Any, page: Page) {
        app.set(name, value)
        page.refresh()
    }

    private fun toggle(title: String, said: String?, name: String, page: Page): Row {
        val on = prefs.optBoolean(name)
        return Row(app, null, title, said, Row.End.On(on)) { set(name, !on, page) }
    }

    // MARK: Appearance

    private fun looks(): Page = Page(app, { Core.word("Appearance") }) { page ->
        val kind = prefs.optString("wall", "gradient")
        val value = prefs.optString("wall_value")
        val strength = prefs.optDouble("wall_strength", 1.0)
        // Choosing a kind shows its first choice at once; a picture is asked for when there is none yet.
        val choose = { to: String ->
            when (to) {
                "colour" -> app.set("wall_value", Wall.swatches[3].first)
                "gradient" -> app.set("wall_value", Wall.all[0].id)
                "picture" -> if (app.home.resolve(Wall.FILE).exists()) app.set("wall_value", Wall.FILE) else null
                else -> null
            }
            if (to == "picture" && !app.home.resolve(Wall.FILE).exists()) app.pick() else set("wall", to, page)
        }
        val swatches = when (kind) {
            "gradient" -> Wall.all.map { one ->
                Swatch(app, Core.word(one.name), intArrayOf(Wall.colour(one.top), Wall.colour(one.end)), null, value == one.id) { set("wall_value", one.id, page) }
            }
            "colour" -> Wall.swatches.map { (hex, name) ->
                val c = Wall.colour(Wall.hex(hex) ?: 0)
                Swatch(app, Core.word(name), intArrayOf(c, c), null, value.equals(hex, true)) { set("wall_value", hex, page) }
            }
            "picture" -> listOf(Swatch(app, Core.word("A picture"), IntArray(0), app.newTab.backdrop.picture, true) { app.pick() })
            else -> emptyList()
        }
        val kinds = listOf("none" to Core.word("Off"), "colour" to Core.word("A colour"), "gradient" to Core.word("A gradient"), "picture" to Core.word("A picture"))
        val background = arrayListOf<View>(Page.block(app, Core.word("Behind a blank tab"), Core.word("Pastel, noir, or a picture of your own"),
            android.widget.LinearLayout(app).apply {
                orientation = android.widget.LinearLayout.VERTICAL
                addView(Page.choices(app, kinds, kind, choose))
                if (swatches.isNotEmpty()) addView(Page.swatches(app, swatches), android.widget.LinearLayout.LayoutParams(-1, -2).apply { topMargin = app.dp(16) })
            }))
        if (kind != "none") {
            val at = if (strength >= 0.85) "1" else if (strength >= 0.55) "0.7" else "0.4"
            val percent = java.text.NumberFormat.getPercentInstance()
            background += Page.block(app, Core.word("Strength"), Core.word("How strongly the background shows"),
                Page.choices(app, listOf("1", "0.7", "0.4").map { it to percent.format(it.toDouble()) }, at) { set("wall_strength", it.toDouble(), page) })
            background += toggle(Core.word("Behind the tab grid too"), Core.word("Your tabs and their groups lie on it"), "wall_behind", page)
        }
        listOf(
            // For older eyes, for dyslexia, and for fewer distractions: first, where it is found.
            card(app, listOf(
                Page.block(app, Core.word("Text size"), Core.word("The app's words and the pages, larger for easier reading"),
                    Page.choices(app, listOf("phone" to Core.word("Like my phone"), "large" to Core.word("Large"), "larger" to Core.word("Larger"), "largest" to Core.word("Largest")),
                        prefs.optString("text_size", "phone")) { set("text_size", it, page) }),
                toggle(Core.word("Easier to read pages"), Core.word("A plain font, with more room between letters, words and lines. It can help with dyslexia"), "easy_read", page),
                toggle(Core.word("Fewer distractions"), Core.word("Nothing on a page moves or plays until you tap it, and the app keeps still"), "calm", page),
            )),
            card(app, listOf(
                Page.block(app, Core.word("Light or dark"), Core.word("System follows your phone"),
                    Page.choices(app, listOf("system" to Core.word("System"), "light" to Core.word("Light"), "dark" to Core.word("Dark")), prefs.optString("theme", "system")) { set("theme", it, page) }),
                toggle(Core.word("Darken pages that stay light"), Core.word("In dark mode, pages with no dark look of their own are darkened"), "dusk", page),
            )),
            card(app, listOf(
                Page.block(app, Core.word("Address bar"), Core.word("Where the bar sits"),
                    Page.choices(app, listOf("bottom" to Core.word("Bottom"), "top" to Core.word("Top")), prefs.optString("bar", "bottom")) { set("bar", it, page) }),
                Page.block(app, Core.word("The page"), Core.word("As a card leaves a little room around the page, with rounded corners"),
                    Page.choices(app, listOf("card" to Core.word("As a card"), "edge" to Core.word("Edge to edge")), if (prefs.optBoolean("page_card", true)) "card" else "edge") {
                        set("page_card", it == "card", page)
                    }),
            )),
            card(app, background),
            card(app, listOf(
                Page.block(app, Core.word("Private tabs"), Core.word("How private tabs and their groups look"),
                    Page.choices(app, listOf("dark" to Core.word("Always dark"), "own" to Core.word("Like other tabs")), prefs.optString("private_look", "dark")) { set("private_look", it, page) }),
            )),
        )
    }

    // MARK: Language

    private fun language(): Page = Page(app, { Core.word("Language") }) {
        val all = Core.ask("languages").optJSONArray("languages")
        val ones = (0 until (all?.length() ?: 0)).map { all!!.getJSONObject(it) }
        fun base(code: String) = code.substringBefore('-')
        val own = ones.firstOrNull { base(it.optString("code")) == base(Speech.phone) }?.optString("name") ?: "English"
        val chosen = Speech.chosen(app)
        val choose = { code: String? -> Speech.choose(app, code) }
        listOf(
            card(app, listOf(Row(app, null, Core.fill("This phone's ({name})", "name" to own), end = Row.End.Check(chosen == null)) { choose(null) })),
            card(app, ones.map { one ->
                val code = one.optString("code", "en")
                Row(app, null, one.optString("name", code), end = Row.End.Check(chosen != null && base(chosen) == base(code))) { choose(code) }
            }),
        )
    }

    // MARK: Search

    private fun search(): Page = Page(app, { Core.word("Search") }) { page ->
        val engine = prefs.optString("engine", "google")
        val custom = prefs.optString("custom_engine")
        val engines = prefs.optJSONArray("engines")
        val rows = ArrayList<View>()
        rows += Page.block(app, Core.word("Search engine"), Core.word("Where words typed in the field are searched"))
        for (i in 0 until (engines?.length() ?: 0)) {
            val one = engines!!.getJSONObject(i)
            rows += Row(app, null, one.optString("name"), end = Row.End.Check(one.optString("id") == engine)) { set("engine", one.optString("id", "google"), page) }
        }
        rows += Row(app, null, Core.word("Custom"), if (engine == "custom") custom else null, Row.End.Check(engine == "custom")) { ownEngine(custom, page) }
        val words = ArrayList<View>()
        words += Page.block(app, Core.word("Site keywords"), Core.word("Type a keyword and words, like “yt cats”, to search that site directly"))
        val kept = prefs.optJSONArray("keywords")
        for (i in 0 until (kept?.length() ?: 0)) {
            val one = kept!!.getJSONObject(i)
            val word = one.optString("keyword")
            words += Row(app, null, word, one.optString("site"), Row.End.Words("×")) {
                app.lay(Ask(app, "$word · ${one.optString("site")}", Core.word("Remove"), true) {
                    Core.ask("remove keyword", "keyword" to word)
                    app.settled(null)
                    page.refresh()
                })
            }
        }
        words += Row(app, R.drawable.plus, Core.word("Add")) { keyword(null, listOf("", ""), page) }
        listOf(card(app, rows), card(app, words))
    }

    private fun ownEngine(now: String, page: Page, why: String? = null) {
        app.lay(Ask(app, Core.word("Custom"), Core.word("Save"), false, why, listOf("https://example.com/search?q=%s" to now)) { said ->
            app.set("custom_engine", said[0])?.let { no -> ownEngine(said[0], page, no) }
            page.refresh()
        })
    }

    private fun keyword(why: String?, now: List<String>, page: Page) {
        app.lay(Ask(app, Core.word("Site keywords"), Core.word("Add"), false, why,
            listOf("yt" to now[0], "https://www.youtube.com/results?search_query=%s" to now[1])) { said ->
            Core.ask("add keyword", "keyword" to said[0], "template" to said[1]).optString("no").takeIf { it.isNotEmpty() }?.let { return@Ask keyword(it, said, page) }
            app.settled(null)
            page.refresh()
        })
    }

    // MARK: Privacy

    private fun privacy(): Page = Page(app, { Core.word("Privacy") }) { page ->
        listOf(
            card(app, listOf(toggle(Core.word("Block ads and trackers"), null, "shield", page))),
            card(app, listOf(
                Row(app, R.drawable.clock, Core.word("Clear history")) {
                    app.lay(Ask(app, Core.word("Clear history"), Core.word("Delete"), true) { app.forget("from" to 0) { page.say(Core.word("History cleared")) } })
                },
                Row(app, R.drawable.globe, Core.word("Cookies and site data"), Core.word("Clearing signs you out of sites")) {
                    app.lay(Ask(app, Core.word("Cookies and site data"), Core.word("Clear data"), true, Core.word("Clearing signs you out of sites")) {
                        app.clearData { page.say(Core.word("Cookies and site data cleared")) }
                    })
                },
            )),
        )
    }

    // MARK: Passwords and About

    private fun passwords(): Page = Page(app, { Core.word("Passwords") }) {
        listOf(card(app, listOf(
            Page.block(app, Core.word("Who keeps your passwords"), Core.fill("Your phone fills them in from the password manager chosen in its settings. {app} keeps none.")),
            Row(app, R.drawable.gear, Core.word("Open the phone's settings")) {
                // The phone's own choice of who fills in passwords.
                runCatching { app.startActivity(Intent(android.provider.Settings.ACTION_REQUEST_SET_AUTOFILL_SERVICE, Uri.parse("package:${app.packageName}"))) }
                    .onFailure { app.startActivity(Intent(android.provider.Settings.ACTION_SETTINGS)) }
            },
        )))
    }

    // Android carries its own WebKit, so the iPhone's line about the phone's own engine is not said here.
    private fun about(): Page = Page(app, { Core.word("About") }) {
        val version = app.packageManager.getPackageInfo(app.packageName, 0).versionName.orEmpty()
        listOf(card(app, listOf(
            Page.block(app, "Antarjāla $version"),
            Page.block(app, Core.word("Credits"), Core.word("Reader script and ad-block rules come from Search by Office Commun, MIT licence.")),
        )))
    }
}

/**
 * The app's own language. Android 13 and later keep it as the phone's per-app language, as its own settings show it;
 * Android 12 has none, so the app keeps it and puts it on its screen as that is made.
 */
object Speech {
    val phone: String get() = android.content.res.Resources.getSystem().configuration.locales[0].toLanguageTag()

    fun chosen(c: android.content.Context): String? =
        if (android.os.Build.VERSION.SDK_INT >= 33) c.getSystemService(android.app.LocaleManager::class.java).applicationLocales.get(0)?.toLanguageTag()
        else kept(c)

    fun kept(c: android.content.Context): String? = c.getSharedPreferences("speech", 0).getString("language", null)

    /** The screen is made again in the language chosen, with Settings open at Language. */
    fun choose(app: MainActivity, code: String?) {
        MainActivity.reopen = true
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            val same = code == chosen(app)
            app.getSystemService(android.app.LocaleManager::class.java).applicationLocales =
                if (code == null) android.os.LocaleList.getEmptyLocaleList() else android.os.LocaleList.forLanguageTags(code)
            if (same) app.recreate()   // no change, so no new screen from the system
        } else {
            app.getSharedPreferences("speech", 0).edit().putString("language", code).commit()
            app.recreate()
        }
    }

    /** Android 12: the language chosen, put on what the screen is made from. */
    fun wrap(base: android.content.Context): android.content.Context {
        if (android.os.Build.VERSION.SDK_INT >= 33) return base
        val code = kept(base) ?: phone   // back to the phone's: the default set before must go too
        val locale = java.util.Locale.forLanguageTag(code)
        java.util.Locale.setDefault(locale)
        val config = android.content.res.Configuration(base.resources.configuration).apply { setLocale(locale); setLayoutDirection(locale) }
        return base.createConfigurationContext(config)
    }
}

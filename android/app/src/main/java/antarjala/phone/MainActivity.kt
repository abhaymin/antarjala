package antarjala.phone

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.InsetDrawable
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.system.Os
import android.text.InputType
import android.text.TextUtils
import android.util.Log
import android.util.TypedValue.COMPLEX_UNIT_PX
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.Window
import android.view.WindowInsets
import android.view.WindowInsetsAnimation
import android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
import android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import antarjala.phone.Look.dp
import java.io.File
import java.util.Locale
import kotlin.math.min
import org.json.JSONArray
import org.json.JSONObject
import org.wpewebkit.WPEApplication
import org.wpewebkit.wpeview.UserContent
import org.wpewebkit.wpeview.WPEResourceError
import org.wpewebkit.wpeview.WPEResourceRequest
import org.wpewebkit.wpeview.WebChromeClient
import org.wpewebkit.wpeview.WebContext
import org.wpewebkit.wpeview.WebView
import org.wpewebkit.wpeview.WebViewClient

// WebKit runs its own processes through this class too, so nothing happens here until a page is wanted.
class App : WPEApplication() {
    /** Keeps its data on the phone. (The engine's own default keeps it in memory on an emulator.) */
    val web by lazy {
        // Where WebKit puts the half-made block list. Android names no such folder to an app's own process.
        Os.setenv("TMPDIR", cacheDir.path, true)
        WebContext(this, false, false)
    }

    /** The private tabs': in memory, for as long as there is one. */
    var apart: WebContext? = null
}

/**
 * One screen: the tab in front, and the bar below it: Back, the site's name with the menu at its start, and the
 * number of tabs, which opens them. Jñānadvāra's has the address above and a row of buttons below. The tabs are kept as the iPhone keeps them (ios/App.swift).
 */
class MainActivity : Activity() {
    val tabs = ArrayList<Tab>()
    lateinit var front: Tab
        private set
    val page: WebView? get() = front.view
    val content: UserContent? get() = front.content
    lateinit var field: EditText
    lateinit var reload: Button
    lateinit var back: ImageButton
    lateinit var menu: ImageButton
    lateinit var count: TextView
    // Jñānadvāra's: the address above the page, and below it a row of five with the door in the middle.
    lateinit var foot: LinearLayout
        private set
    lateinit var ahead: ImageButton
        private set
    lateinit var door: ImageButton
        private set
    private lateinit var fresh: ImageButton
    private lateinit var closed: android.widget.ImageView
    lateinit var grid: Grid
    lateinit var newTab: NewTab
    lateinit var offers: Offers
    lateinit var strip: TextView
    lateinit var dock: FrameLayout            // the bar, or the strip it becomes while one reads, or the finder
    private lateinit var finder: LinearLayout
    private lateinit var found: TextView
    val layers = ArrayList<View>()            // over the screen: the menu, a list, a question
    val downloads by lazy { Downloads(this) }
    val vault by lazy { Vault(this) }
    val passkeys by lazy { Passkeys(this) }
    var small = false                         // the bar is a strip, while one reads
        private set
    private var seen = 0
    private var turned = 0
    private var typed = ""
    private var filling = false               // the field is being finished by us, not typed in
    var top = 0                               // the room the system's bars take, above and below
        private set
    var navigation = 0
        private set
    private lateinit var said: TextView
    private lateinit var room: ScrollView   // over the page, so it is there only while it has something to say
    private lateinit var clear: ImageButton
    lateinit var line: ProgressBar   // across the top of the page while it loads
    private lateinit var screen: FrameLayout
    private lateinit var root: LinearLayout
    lateinit var bar: LinearLayout
    private lateinit var middle: FrameLayout
    lateinit var edge: Edge
        private set
    private lateinit var resting: InsetDrawable
    private lateinit var edited: InsetDrawable
    private var goesBack = false
    val heard = ArrayList<String>()
    var filter: UserContent.Filter? = null
    var prefs = JSONObject()
        private set
    lateinit var home: File
        private set
    private lateinit var scripts: JSONObject
    private val ease by lazy { assets.open("ease.js").bufferedReader().readText() }
    private var settled = false
    private var clock = 0
    private var due = false
    private var written = ""
    private val later = Handler(Looper.getMainLooper())
    val url: String get() = front.url

    companion object {
        /** Pages kept live: the one in front and the two used before it. */
        const val LIVE = 3
        private const val PICK = 7
        /** Made again for a new language: Settings is opened again where it was. */
        var reopen = false
        /** The screen there is now, for the test, which goes on across a new one. */
        var shown: MainActivity? = null
            private set
    }

    override fun attachBaseContext(base: android.content.Context) = super.attachBaseContext(Speech.wrap(base))

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        shown = this
        home = filesDir.resolve("antarjala")
        Core.ask("open", "dir" to home.path, "lang" to Locale.getDefault().toLanguageTag())
        prefs = Core.ask("settings")
        Look.dark = night()
        ease()
        build()
        Tab.setUp(this, root)

        val last = Core.ask("tabs")
        last.optJSONArray("tabs")?.let { all -> for (i in 0 until all.length()) tabs += Tab(false, all.getJSONObject(i)) }
        if (tabs.isEmpty()) tabs += Tab()
        front = tabs[last.optInt("active").coerceIn(0, tabs.size - 1)]
        Tab.tidy(tabs)

        scripts = Core.ask("page")
        (application as App).web   // the engine starts with its first context; the ad blocker is made by it
        // A page waits for the ad blocker; one that could not be made is said so, and pages load without it.
        // ponytail: compiled at every start; load the saved one once the list is long enough to be felt.
        UserContent.compileFilter(filesDir.resolve("shield").path, "shield", scripts.getString("shield")) { made, why ->
            if (made == null) Log.e("Antarjala", "No ad blocking: $why")
            filter = made
            settled = true
            for (tab in tabs) { tab.content?.setFilter(made); if (tab.waiting) start(tab) }
        }
        colour()
        place()
        bring(front)
        if (reopen) { reopen = false; Settings(this).reopen() }
        if (state == null) take(intent)
    }

    /** Dark when Settings says so, or when the phone is and Settings leaves it to the phone. */
    private fun night() = when (prefs.optString("theme")) {
        "dark" -> true
        "light" -> false
        else -> resources.configuration.isNightModeActive
    }

    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        keep()
    }

    override fun onPause() {
        super.onPause()
        keep()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        take(intent)
    }

    private fun take(intent: Intent) {
        if (intent.action == Intent.ACTION_VIEW) intent.dataString?.let { showGrid(false); load(it) }
        if (BuildConfig.SELFTEST) intent.getStringExtra("script")?.let { Script(this, it).run() }
    }

    // MARK: tabs

    private fun touch(tab: Tab) { tab.used = ++clock }

    /** A page for a tab, with the scripts every page has and the ad blocker. A private one keeps nothing. */
    private fun make(tab: Tab, opener: WebView? = null): WebView {
        val app = application as App
        val context = if (tab.secret) app.apart ?: WebContext(this, true, false).also { app.apart = it } else app.web
        // A window a page opens shares its process and its session, so the page can reach it.
        val view = if (opener != null) WebView(this, opener) else WebView(this, context)
        val content = UserContent(view.page!!)
        content.addMessageHandler("proof") { heard += it }
        content.addMessageHandler("searchPage") { said ->
            val p = runCatching { JSONObject(said) }.getOrNull() ?: return@addMessageHandler
            if (tab === front && p.has("y")) moved(p.optInt("y"), p.optInt("max"))
        }
        content.addMessageHandler("searchForms", Vault.WORLD) { vault.onFormMessage(tab, it) }
        content.addMessageHandler("searchPasskey") { passkeys.hear(tab, it) }
        content.addScript(scripts.getString("bridge"), true, false)
        content.addScript(scripts.getString("page"), true, true)
        content.addScript(scripts.optString("ease", ease), true, false)
        val pwKeeper = prefs.optString("passwords", "browser")
        if (pwKeeper == "browser" || pwKeeper == "bitwarden") {
            content.addScript(scripts.optString("forms", ""), true, true, Vault.WORLD)
        }
        if (pwKeeper == "bitwarden") content.addScript(scripts.getString("passkeys"), true, true)
        if (settled) content.setFilter(filter)
        tab.view = view
        tab.content = content
        view.settings.autofillMode = if (tab.secret || pwKeeper != "system") org.wpewebkit.wpeview.WebSettings.AUTOFILL_OFF else org.wpewebkit.wpeview.WebSettings.AUTOFILL_FILL_AND_SAVE
        eased(tab)
        view.webViewClient = object : WebViewClient() {
            var before = ""   // where it was, for a link that turns out to be a file
            override fun onPageStarted(view: WebView, to: String) { before = tab.url; tab.leaving = true; tab.reading = false; tab.dusky = false
                if (tab === front && finder.visibility == View.VISIBLE) endFind()   // what was found was on the page before
                at(tab, to)
            }
            override fun onDownloadStart(view: WebView, download: org.wpewebkit.wpeview.WPEDownload) {
                if (before.isNotEmpty()) at(tab, before)
                downloads.start(download, tab.secret)
            }
            override fun doUpdateVisitedHistory(view: WebView, to: String, isReload: Boolean) {
                if (tab.leaving) { tab.leaving = false; if (passkeys.of(tab)) passkeys.decline() }   // another page, not a step within the one
                tab.loaded = to
                at(tab, to)
            }
            override fun onPageFinished(view: WebView, to: String) { tab.shown = true; visited(tab); dusk(tab); eased(tab); vault.movedOn(tab); if (tab === front) render() }

            // A page that stops is opened again by itself, twice; the third time in a row it is said.
            override fun onWebProcessTerminated(view: WebView, reason: Int) {
                val now = System.currentTimeMillis()
                tab.deaths = if (now - tab.fell > 60_000) 1 else tab.deaths + 1
                tab.fell = now
                if (tab !== front) return drop(tab)   // one behind opens again when it is looked at
                if (tab.deaths < 3) { drop(tab); start(tab) } else { tab.died = true; render() }
            }

            // The engine has a page of its own for this, in English alone. The card says it instead, and the engine's
            // stays below, unseen: Back leads from it to the page before. (It says nothing of a load that was stopped.)
            override fun onReceivedError(view: WebView, request: WPEResourceRequest, error: WPEResourceError) {
                if (!request.isForMainFrame) return
                tab.lost = request.url.toString()
                tab.why = error.description
                if (tab === front) { loading(100); render() }
            }
        }
        view.setWebChromeClient(object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, progress: Int) { if (tab === front) loading(progress) }
            override fun onReceivedTitle(view: WebView, title: String) {
                if (tab.lost != null || title.isEmpty()) return
                tab.title = title
                if (tab.owed || (tab.shown && title != tab.titled)) visited(tab)
                soon()
            }

            // A link that wants a window of its own gets a tab beside the one it is in, and in its group.
            override fun onCreateWindow(view: WebView, gesture: Boolean): WebView {
                val child = Tab(tab.secret).also { it.group = tab.group }
                tabs.add(tabs.indexOf(tab) + 1, child)
                val made = make(child, view)
                bring(child)
                return made
            }

            override fun onCloseWindow(view: WebView) { if (tab in tabs) close(tab) }
        })
        middle.addView(view, 0, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        view.visibility = View.INVISIBLE   // until it has something to show: an empty one is white, at night too
        return view
    }

    /** Whether the person has this tab's page before them, with nothing over it. */
    fun reads(tab: Tab) = tab === front && tab in tabs && layers.isEmpty() && grid.visibility != View.VISIBLE

    private fun drop(tab: Tab) {
        passkeys.gone(tab)
        tab.loaded = ""
        tab.view?.let { it.stopLoading(); middle.removeView(it); it.destroy() }
        tab.view = null
        tab.content = null
        tab.shown = false
    }

    /** Opens the tab's address, or takes up its page and history where they were left. */
    private fun start(tab: Tab) {
        if (!settled) { tab.waiting = true; return }
        tab.waiting = false
        if (tab.url.isEmpty()) return
        val view = tab.view ?: make(tab)
        val way = tab.way
        tab.way = null
        if (way == null || !view.restoreState(way)) view.loadUrl(tab.url)
    }

    /** The scripts a page has are given to it once: the pages are opened again, where they were. */
    private fun anew() {
        for (tab in tabs) if (tab.view != null) {
            if (tab.shown && !tab.died && tab.lost == null) tab.way = tab.view?.saveState()
            drop(tab)
        }
        if (front.lost == null) start(front)
    }

    /** Puts a tab in front. */
    fun bring(tab: Tab) {
        if (::front.isInitialized && tab !== front) { stopEditing(); passkeys.decline(); pose(front) }
        front = tab
        touch(tab)
        if (tab.view == null && tab.url.isNotEmpty() && tab.lost == null) { tab.died = false; start(tab) }
        trim(LIVE)
        render()
        soon()
    }

    private fun trim(most: Int) {
        for (tab in tabs.filter { it.view != null }.sortedByDescending { it.used }.drop(most)) {
            if (tab === front) continue
            if (tab.shown && !tab.died && tab.lost == null) tab.way = tab.view?.saveState()
            drop(tab)
        }
    }

    @Deprecated("the system still calls it") override fun onTrimMemory(level: Int) {
        @Suppress("DEPRECATION") super.onTrimMemory(level)
        if (level >= TRIM_MEMORY_RUNNING_LOW) trim(1)
    }

    /** Takes the tab's picture while it can still be seen. */
    private fun pose(tab: Tab, then: () -> Unit = {}) {
        val view = tab.view
        if (view == null || !tab.shown || tab.died || tab.lost != null || view.visibility != View.VISIBLE) return then()
        view.captureSnapshot { made ->
            if (made != null) {
                val w = 360
                tab.picture = if (made.width > w) android.graphics.Bitmap.createScaledBitmap(made, w, made.height * w / made.width, true) else made
            }
            then()
        }
    }

    /** A new tab, or the empty one there already is. */
    fun open(secret: Boolean) {
        val tab = tabs.firstOrNull { it.blank && it.secret == secret } ?: Tab(secret).also { tabs += it }
        bring(tab)
        showGrid(false)
    }

    /** An address in a tab of its own, beside the one in front when it is of its kind. */
    fun open(to: String, secret: Boolean) {
        val tab = Tab(secret)
        if (secret == front.secret) { tabs.add(tabs.indexOf(front) + 1, tab); tab.group = front.group } else tabs += tab
        bring(tab)
        load(to)
    }

    fun close(tab: Tab) {
        val at = tabs.indexOf(tab).takeIf { it >= 0 } ?: return
        tabs.removeAt(at)
        drop(tab)
        val app = application as App
        if (tabs.none { it.secret }) { app.apart?.destroy(); app.apart = null }   // its cookies and caches go with it
        if (tab === front) {
            // The next of its kind, else the one before; after the last private tab, the one last used.
            val next = tabs.drop(at).firstOrNull { it.secret == tab.secret } ?: tabs.take(at).lastOrNull { it.secret == tab.secret }
                ?: tabs.maxByOrNull { it.used }
            if (next == null) tabs += Tab()
            bring(next ?: tabs[0])
        }
        keep()
        if (!tab.secret) Tab.tidy(tabs)
        render()
        if (grid.visibility == View.VISIBLE) grid.fill()
    }

    fun showGrid(up: Boolean) {
        if ((grid.visibility == View.VISIBLE) == up) return
        stopEditing()
        if (up) {
            grid.side(front.secret)
            pose(front) { if (grid.visibility == View.VISIBLE) grid.fill() }
            grid.alpha = 0f
            grid.visibility = View.VISIBLE
            grid.animate().alpha(1f).setDuration(Look.moving(200)).withEndAction(null)
        } else {
            grid.animate().alpha(0f).setDuration(Look.moving(200)).withEndAction { grid.visibility = View.GONE; grid.alpha = 1f }
        }
        backward()
    }

    /** Written a moment after a change, and at once when the app is left. */
    private fun soon() {
        if (due) return
        due = true
        later.postDelayed({ if (due) keep() }, 300)
    }

    fun keep() {
        due = false
        val mine = tabs.filter { !it.secret }
        val now = mine.indices.maxByOrNull { mine[it].used } ?: 0
        val what = JSONArray(mine.map { it.saved })
        val text = "$now $what"
        if (text == written) return
        if (Core.ask("keep", "tabs" to what, "active" to now).has("ok")) written = text
    }

    private fun visited(tab: Tab) {
        // Its title can come after the page is whole (WebKit says the address first): the visit waits a moment, and is told again.
        val to = tab.view?.url.orEmpty()
        val title = tab.title.ifEmpty { tab.view?.title.orEmpty() }
        tab.owed = title.isEmpty() && !tab.owed
        if (tab.owed) return later.postDelayed({ if (tab.owed) visited(tab) }, 2000).let {}
        if (tab.secret || !(to.startsWith("http:") || to.startsWith("https:"))) return
        Core.ask("visit", "url" to to, "title" to title)
        tab.titled = title
    }


    // MARK: the page

    fun load(to: String) {
        val tab = front
        tab.lost = null
        tab.died = false
        tab.way = null
        tab.url = to
        tab.title = ""
        if (tab.view == null) make(tab)
        start(tab)
        trim(LIVE)
        render()
        soon()
    }

    /** Where a tab's page is. One that takes the place of a failed one is shown once the first of it is here. */
    private fun at(tab: Tab, to: String) {
        if (tab.lost != null && to != tab.lost) tab.lost = null
        if (to.isNotEmpty() && to != "about:blank" && tab.lost == null) tab.url = to
        if (tab === front) render()
        soon()
    }

    /** Shows the tab in front as it is: its page, the new tab, or the card that says why it isn't there. */
    fun render() {
        if (!::front.isInitialized) return
        val tab = front
        for (one in tabs) one.view?.visibility = if (one === tab && tab.lost == null && !tab.died && one.url.isNotEmpty()) View.VISIBLE else View.INVISIBLE
        newTab.visibility = if (tab.blank) View.VISIBLE else View.GONE
        if (tab.blank) newTab.dress(prefs, Look.dark, tab.secret)
        when {
            tab.lost != null -> {
                // Kept apart: why may read the other way.
                said.text = Core.word("The page couldn't open: {why}").replace("{why}", "⁨${tab.why}⁩")
                said.visibility = View.VISIBLE
                room.visibility = View.VISIBLE
            }
            tab.died -> {
                said.text = Core.word("It stopped three times in a row, so it wasn't opened again. Your other tabs are fine.")
                said.visibility = View.VISIBLE
                room.visibility = View.VISIBLE
            }
            else -> { said.visibility = View.GONE; room.visibility = View.GONE }
        }
        if (tab.view == null || tab.view?.progress == 100) loading(100)
        if (tab.blank || tab.lost != null) shrink(false)
        val n = tabs.count { it.secret == tab.secret }
        count.text = if (n > 99) "∞" else n.toString()
        count.contentDescription = Core.word(if (tab.secret) "Private tabs" else "Tabs")
        count.stateDescription = n.toString()
        colour()
        if (!field.isFocused) name()
        backward()
    }

    fun again() {
        val tab = front
        tab.lost = null
        tab.deaths = 0
        if (tab.died || tab.view == null) { tab.died = false; drop(tab); start(tab) } else tab.view?.reload()
        render()
    }

    /** Shown from the start of a load to its end; it fades in and out, and moves without easing when motion is off. */
    private fun loading(progress: Int) {
        val on = progress in 1..99
        if (on && line.alpha == 0f) line.setProgress(0, false)
        line.setProgress(progress, on && android.animation.ValueAnimator.areAnimatorsEnabled())
        line.animate().alpha(if (on) 1f else 0f).setDuration(Look.moving(200))
    }

    /** Said a moment over the bar, or over what is in front. */
    fun note(text: String) = Note.show(this, text, screen, when {
        layers.isNotEmpty() -> navigation
        !above -> dock.height + root.paddingBottom - dock.translationY.toInt()
        Look.door && foot.isShown -> foot.height + root.paddingBottom
        else -> navigation
    })

    /** A site for the new tab, asked for by its address. */
    fun askForSite() {
        val box = EditText(this).apply {
            hint = Core.word("Site address")
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            setSingleLine()
        }
        val frame = FrameLayout(this).apply { setPadding(dp(24), dp(8), dp(24), 0); addView(box) }
        AlertDialog.Builder(this).setTitle(Core.word("Add a site")).setView(frame)
            .setNegativeButton(Core.word("Cancel"), null)
            .setPositiveButton(Core.word("Add")) { _, _ -> addTile(box.text.toString(), "") }
            .show()
        box.requestFocus()
    }

    fun addTile(text: String, title: String) {
        Core.ask("add tile", "text" to text, "title" to title).optString("no").takeIf { it.isNotEmpty() }?.let(::note)
        newTab.fill()
    }

    // MARK: the screen

    private fun build() {
        line = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply { alpha = 0f; max = 100 }
        reload = Button(this).apply {
            text = Core.word("Reload")
            isAllCaps = false
            setOnClickListener { again() }   // not asked for anew, which Back would stop at
            setTypeface(Typeface.create(Typeface.DEFAULT, 600, false))
        }
        said = TextView(this).apply {
            gravity = Gravity.CENTER
            visibility = View.GONE
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_ASSERTIVE
        }
        field = EditText(this).apply {
            hint = Core.word("Search or enter address")
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            imeOptions = EditorInfo.IME_ACTION_GO or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            maxLines = 1
            includeFontPadding = false
            if (Build.VERSION.SDK_INT >= 35) isLocalePreferredLineHeightForMinimumUsed = false   // Urdu's is too tall for a bar
            gravity = Gravity.CENTER
            textDirection = View.TEXT_DIRECTION_FIRST_STRONG_LTR   // an address reads from the left in every language
            setSelectAllOnFocus(true)
            // The keyboard is asked for: Android 17 leaves it away when the tap that brings the focus also selects the text.
            setOnFocusChangeListener { _, on -> name(); backward(); editing(); if (on) { typed = ""; post(::keyboard) } else offers.hide() }
            addTextChangedListener(object : android.text.TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: android.text.Editable?) { if (!filling && isFocused) offer() }
            })
            addOnLayoutChangeListener { _, l, _, r, _, wasL, _, wasR, _ -> if (r - l != wasR - wasL) post { if (!isFocused) name() } }
            setOnClickListener { keyboard() }
            setOnEditorActionListener { _, _, _ -> go(); true }
        }
        back = ImageButton(this).apply {
            setImageResource(R.drawable.back)
            background = null
            contentDescription = Core.word("Back")
            setOnClickListener { page?.goBack() }
        }
        clear = ImageButton(this).apply {
            setImageResource(R.drawable.clear)
            background = null
            contentDescription = Core.word("Clear the address")
            visibility = View.GONE
            setOnClickListener { field.text.clear() }
        }
        // At the start of the address, as the boards draw it.
        menu = ImageButton(this).apply {
            setImageResource(R.drawable.more)
            background = null
            contentDescription = Core.word("Menu")
            setOnClickListener { showMenu() }
        }
        // The number of tabs in a square, as the boards draw it; it opens them.
        count = TextView(this).apply {
            gravity = Gravity.CENTER
            setTypeface(Typeface.create(Typeface.DEFAULT, 600, false))
            setOnClickListener { showGrid(true) }
        }
        fresh = ImageButton(this).apply {
            setImageResource(R.drawable.reload); background = null; contentDescription = Core.word("Reload"); setOnClickListener { again() }
        }
        closed = Look.icon(this, R.drawable.lock)
        ahead = ImageButton(this).apply {
            setImageResource(R.drawable.forward); background = null; contentDescription = Core.word("Forward"); setOnClickListener { page?.goForward() }
        }
        door = Look.leaf(this, R.drawable.search, Core.word("Search or enter address")) { edit() }
        foot = LinearLayout(this).apply {
            gravity = Gravity.CENTER
            if (Look.door) {
                menu.setImageResource(R.drawable.menu)
                count.gravity = Gravity.CENTER
                for (one in listOf(back, ahead, door, count, menu)) {
                    if (childCount > 0) addView(View(context), LinearLayout.LayoutParams(0, 1, 1f))
                    addView(one, LinearLayout.LayoutParams(if (one === count) dp(56) else dp(48), dp(48)))
                }
                setPadding(dp(16), 0, dp(16), 0)
            }
        }
        edge = Edge()
        newTab = NewTab(this)
        middle = FrameLayout(this)
        middle.addView(newTab, MATCH_PARENT, MATCH_PARENT)
        middle.addView(line, FrameLayout.LayoutParams(MATCH_PARENT, dp(3), Gravity.TOP))
        middle.addView(edge, MATCH_PARENT, MATCH_PARENT)
        val notice = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(dp(32), dp(24), dp(32), dp(24))
            addView(said, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { bottomMargin = dp(24) })
            addView(reload, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        }
        // It scrolls for the largest text on a phone held sideways.
        room = ScrollView(this).apply { isFillViewport = true; visibility = View.GONE; addView(notice, MATCH_PARENT, WRAP_CONTENT) }
        middle.addView(room, MATCH_PARENT, MATCH_PARENT)
        bar = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            if (!Look.door) addView(back, LinearLayout.LayoutParams(dp(48), dp(48)).apply { marginStart = dp(8) })
            addView(FrameLayout(context).apply {
                addView(field, MATCH_PARENT, MATCH_PARENT)
                if (Look.door) {
                    addView(closed, FrameLayout.LayoutParams(dp(20), dp(20), Gravity.START or Gravity.CENTER_VERTICAL).apply { marginStart = dp(14) })
                    addView(fresh, FrameLayout.LayoutParams(dp(48), dp(48), Gravity.END))
                } else addView(menu, FrameLayout.LayoutParams(dp(48), dp(48), Gravity.START))
                addView(clear, FrameLayout.LayoutParams(dp(48), dp(48), Gravity.END))
            }, LinearLayout.LayoutParams(0, dp(48), 1f).apply { marginStart = dp(8); marginEnd = dp(8) })
            if (!Look.door) addView(count, LinearLayout.LayoutParams(dp(48), dp(48)).apply { marginEnd = dp(8) })
        }
        // While one reads, the bar is a strip with the site's name; pressed, the bar again.
        strip = TextView(this).apply {
            gravity = Gravity.CENTER
            textSize = 13f
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.START
            visibility = View.GONE
            setOnClickListener { shrink(false) }
        }
        found = TextView(this).apply { gravity = Gravity.CENTER; textSize = 14f }
        val looking = EditText(this).apply {
            hint = Core.word("Find on page")
            setSingleLine()
            textSize = 16f
            imeOptions = EditorInfo.IME_ACTION_SEARCH
            setPadding(dp(16), 0, dp(16), 0)
            addTextChangedListener(object : android.text.TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
                override fun afterTextChanged(s: android.text.Editable?) = look(s.toString())
            })
            setOnEditorActionListener { _, _, _ -> page?.findNext(true); true }
        }
        fun press(icon: Int, word: String, act: () -> Unit) = ImageButton(this).apply {
            setImageResource(icon); background = null; contentDescription = Core.word(word); setOnClickListener { act() }
        }
        finder = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            visibility = View.GONE
            addView(looking, LinearLayout.LayoutParams(0, dp(44), 1f).apply { marginStart = dp(8) })
            addView(found, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { marginStart = dp(8); marginEnd = dp(4) })
            addView(press(R.drawable.chev, "Back") { page?.findNext(false) }.apply { rotation = 270f }, LinearLayout.LayoutParams(dp(48), dp(48)))
            addView(press(R.drawable.chev, "Forward") { page?.findNext(true) }.apply { rotation = 90f }, LinearLayout.LayoutParams(dp(48), dp(48)))
            addView(Look.text(this@MainActivity, Core.word("Done"), 17f, weight = 600).apply {
                gravity = Gravity.CENTER; minWidth = dp(48); setPadding(dp(8), 0, dp(12), 0)
                setOnClickListener { endFind() }
            }, LinearLayout.LayoutParams(WRAP_CONTENT, dp(48)))
        }
        dock = FrameLayout(this).apply {
            addView(bar, MATCH_PARENT, MATCH_PARENT)
            addView(strip, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT).apply { marginStart = dp(16); marginEnd = dp(16) })
            addView(finder, MATCH_PARENT, MATCH_PARENT)
        }
        root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            defaultFocusHighlightEnabled = false
            isFocusableInTouchMode = true   // takes the focus when the address gives it up
            addView(middle, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            addView(dock, LinearLayout.LayoutParams(MATCH_PARENT, dp(56)))
        }
        grid = Grid(this).apply { visibility = View.GONE }
        offers = Offers(this)
        screen = FrameLayout(this).apply {
            addView(root, MATCH_PARENT, MATCH_PARENT)
            addView(offers, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM).apply { marginStart = dp(8); marginEnd = dp(8) })
            addView(grid, MATCH_PARENT, MATCH_PARENT)
        }
        // The keyboard lifts the bar over a page that keeps its size. Only for a field of the page is the page made smaller.
        var moving = false
        fun lift(insets: WindowInsets) {
            if (above) {
                dock.translationY = 0f
                offers.translationY = (root.paddingTop + dock.height + dp(8)).toFloat()
                return
            }
            dock.translationY = -(keyboard(insets) - root.paddingBottom).coerceAtLeast(0).toFloat()
            offers.translationY = dock.translationY - dock.height - root.paddingBottom - dp(8)
        }
        screen.setOnApplyWindowInsetsListener { _, insets ->
            val edge = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            val pages = !field.isFocused && (page?.inputFieldType ?: InputType.TYPE_NULL) != InputType.TYPE_NULL
            root.setPadding(edge.left, edge.top, edge.right, if (pages) maxOf(edge.bottom, keyboard(insets)) else edge.bottom)
            foot.visibility = if (Look.door && !(pages && keyboard(insets) > 0)) View.VISIBLE else View.GONE   // what is typed in needs the room
            grid.setPadding(edge.left, edge.top, edge.right, edge.bottom)
            top = edge.top
            navigation = edge.bottom
            for (layer in layers) if (layer is Sheet) { layer.setPadding(edge.left, 0, edge.right, 0); layer.inset() } else if (layer !is Menu) layer.setPadding(0, edge.top, 0, maxOf(edge.bottom, keyboard(insets)))   // a question stays above the keyboard
            if (!moving) lift(insets)
            WindowInsets.CONSUMED
        }
        screen.setWindowInsetsAnimationCallback(object : WindowInsetsAnimation.Callback(DISPATCH_MODE_STOP) {
            override fun onPrepare(animation: WindowInsetsAnimation) { moving = true }
            override fun onProgress(insets: WindowInsets, running: List<WindowInsetsAnimation>) = insets.also(::lift)
            override fun onEnd(animation: WindowInsetsAnimation) { moving = false; screen.requestApplyInsets() }
        })
        requestWindowFeature(Window.FEATURE_NO_TITLE)
        window.setDecorFitsSystemWindows(false)
        screen.layoutDirection = android.text.TextUtils.getLayoutDirectionFromLocale(Locale.getDefault())   // Android 12 leaves it as the phone's
        setContentView(screen)
        root.requestFocus()
    }

    override fun onConfigurationChanged(new: Configuration) {
        super.onConfigurationChanged(new)
        wear()
    }

    /** The desktop's greys (src/view.rs, `pal`). Over the new tab the bar is as clear as the background lets it be. */
    private fun colour() {
        val dark = Look.dark
        val ground = Look.ground
        val frame = Look.frame
        val ink = Look.ink
        val wash = Look.wash
        val over = front.blank
        root.setBackgroundColor(frame)
        bar.setBackgroundColor(frame)
        edge.colour(frame, Look.line)
        middle.setBackgroundColor(ground)
        foot.setBackgroundColor(frame)
        Look.dressLeaf(door)
        for (one in listOf(back, clear, menu, ahead, fresh, closed)) one.imageTintList = ColorStateList.valueOf(ink)
        dock.setBackgroundColor(frame)
        strip.setTextColor(ink)
        found.setTextColor(Look.quiet)
        for (i in 0 until finder.childCount) (finder.getChildAt(i) as? ImageButton)?.imageTintList = ColorStateList.valueOf(ink)
        (finder.getChildAt(0) as EditText).apply { setTextColor(ink); setHintTextColor(Look.quiet); background = Look.round(this@MainActivity, wash, 16) }
        (finder.getChildAt(4) as TextView).setTextColor(ink)
        // The bar's text grows with the phone's, up to 1.3 times, and then stops: the bar has one line.
        val grown = min(resources.configuration.fontScale * Look.scale, 1.3f)
        field.setTextSize(COMPLEX_UNIT_PX, dp(16) * grown)
        field.setTextColor(ink)
        field.setHintTextColor(Look.quiet)
        count.setTextSize(COMPLEX_UNIT_PX, dp(12) * grown)
        count.setTextColor(ink)
        if (Look.door) {   // the list, and how many are on it
            val list = getDrawable(R.drawable.list)!!.mutate().apply { setTint(ink); setBounds(0, 0, dp(24), dp(24)) }
            count.setCompoundDrawablesRelative(list, null, null, null)
            count.compoundDrawablePadding = dp(4)
            count.setPaddingRelative(dp(if (count.length() > 1) 4 else 8), 0, 0, 0)
            count.gravity = Gravity.CENTER_VERTICAL or Gravity.START
        } else count.background = InsetDrawable(Look.round(this, 0, 5, ink, 1.5f), dp(12))
        fun look(shape: GradientDrawable.() -> Unit): InsetDrawable {
            val spare = dp(48) - dp(40)   // 40 to see, 48 to touch
            return InsetDrawable(GradientDrawable().apply { cornerRadius = dp(16).toFloat(); shape() }, 0, spare - spare / 2, 0, spare / 2)
        }
        resting = look { setColor(if (over && !front.secret) ground else wash) }
        edited = look { setColor(ground); setStroke(dp(2), ink) }
        line.progressTintList = ColorStateList.valueOf(ink)
        line.progressBackgroundTintList = ColorStateList.valueOf(0)
        editing()
        said.setTextColor(Look.quiet)
        said.textSize = 16f
        reload.textSize = 16f
        reload.setTextColor(ground)
        reload.background = GradientDrawable().apply { cornerRadius = dp(16).toFloat(); setColor(ink) }
        reload.minHeight = dp(48)
        reload.setPadding(dp(24), 0, dp(24), 0)
        window.statusBarColor = frame
        window.navigationBarColor = frame
        window.isNavigationBarContrastEnforced = false
        val bars = APPEARANCE_LIGHT_STATUS_BARS or APPEARANCE_LIGHT_NAVIGATION_BARS
        window.insetsController?.setSystemBarsAppearance(if (dark) 0 else bars, bars)
    }

    /** While the address is edited it has the whole bar, a line around it and a button that empties it. */
    private fun editing() {
        val on = field.isFocused
        if (Look.door) seat(on) else {
            back.visibility = if (on) View.GONE else View.VISIBLE
            count.visibility = back.visibility
            menu.visibility = back.visibility
        }
        clear.visibility = if (on) View.VISIBLE else View.GONE
        (field.parent as View).layoutParams = LinearLayout.LayoutParams(0, dp(48), 1f).apply { marginStart = dp(8); marginEnd = dp(8) }
        field.background = if (on) edited else resting
        field.setPaddingRelative(dp(if (Look.door && on) 16 else 48), 0, dp(48), 0)
    }

    /** Jñānadvāra's address: over the page, and away on a new tab, whose doorway asks for it, until it is typed in. */
    private fun seat(on: Boolean) {
        val bare = front.blank
        fresh.visibility = if (on || bare) View.GONE else View.VISIBLE
        closed.visibility = if (!on && url.startsWith("https:") && front.lost == null && page?.certificate != null) View.VISIBLE else View.GONE
        dock.visibility = if (bare && !on && finder.visibility != View.VISIBLE) View.INVISIBLE else View.VISIBLE
        dock.outlineProvider = null
        dock.translationZ = dp(2).toFloat()   // the new tab lies under it, so nothing moves when it comes
        val card = !bare && prefs.optBoolean("page_card", true)
        val side = if (card) dp(6) else 0
        val over = if (bare) -dp(56) else 0
        (middle.layoutParams as LinearLayout.LayoutParams).let { if (it.leftMargin != side) { it.setMargins(side, 0, side, side); middle.requestLayout() } }
        (dock.layoutParams as LinearLayout.LayoutParams).let { if (it.bottomMargin != over) { it.bottomMargin = over; dock.requestLayout() } }
        newTab.asks?.alpha = if (on) 0f else 1f   // it is asked above now
        edge.visibility = if (card) View.VISIBLE else View.GONE
    }

    /** The address, to be typed in: from the door, or the doorway of a new tab. */
    fun edit() {
        dock.visibility = View.VISIBLE   // what is not seen takes no focus
        if (field.isFocused) keyboard() else field.requestFocus()
    }

    // Back ends the editing of the address, closes the tabs, then goes back a page, then leaves the app.
    private fun stepBack() {
        when {
            layers.isNotEmpty() -> (layers.last() as Layer).leave()
            finder.visibility == View.VISIBLE -> endFind()
            field.isFocused -> stopEditing()
            grid.visibility == View.VISIBLE -> showGrid(false)
            else -> page?.goBack()
        }
    }

    private fun canGoBack() = page?.canGoBack() == true

    @Deprecated("Android 12") override fun onBackPressed() {
        @Suppress("DEPRECATION") if (ours()) stepBack() else super.onBackPressed()
    }

    private val backStep by lazy { OnBackInvokedCallback(::stepBack) }

    /** Android 13 and later ask beforehand whether Back is ours, to show what it leads to. */
    fun backward() {
        back.isEnabled = canGoBack()
        back.alpha = if (back.isEnabled) 1f else 0.4f
        ahead.isEnabled = page?.canGoForward() == true
        ahead.alpha = if (ahead.isEnabled) 1f else 0.4f
        val ours = ours()
        if (Build.VERSION.SDK_INT < 33 || ours == goesBack) return
        goesBack = ours
        if (ours) onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, backStep)
        else onBackInvokedDispatcher.unregisterOnBackInvokedCallback(backStep)
    }

    private fun ours() = back.isEnabled || field.isFocused || grid.visibility == View.VISIBLE || layers.isNotEmpty() || finder.visibility == View.VISIBLE

    /** The site's name, or the whole address while it is being edited. */
    private fun name() {
        filling = true
        val editing = field.isFocused
        field.gravity = if (editing) Gravity.CENTER_VERTICAL or Gravity.START else Gravity.CENTER
        val text = if (url.isEmpty()) "" else Core.ask(if (editing) "editable" else "host", "url" to url).optString("text")
        // A name too long loses its beginning: its end says whose site it is. (A field that can be edited won't by itself.)
        val room = field.width - 2 * dp(48)
        field.setText(if (editing || room <= 0) text else TextUtils.ellipsize(text, field.paint, room.toFloat(), TextUtils.TruncateAt.START))
        if (editing) field.selectAll()
        filling = false
    }

    private fun go() {
        val to = Core.ask("go", "text" to field.text.toString()).optString("url")
        if (to.isEmpty()) return
        stopEditing()
        load(to)
    }

    private fun keyboard(insets: WindowInsets) = insets.getInsets(WindowInsets.Type.ime()).bottom

    private fun keyboard() { window.insetsController?.show(WindowInsets.Type.ime()) }

    fun stopEditing() {
        root.requestFocus()
        window.insetsController?.hide(WindowInsets.Type.ime())
    }

    fun showMenu() { stopEditing(); if (layers.isEmpty()) lay(Menu(this)) }

    // MARK: what lies over the screen

    fun lay(layer: View) {
        stopEditing()
        screen.addView(layer, MATCH_PARENT, MATCH_PARENT)
        layers += layer
        screen.requestApplyInsets()
        layer.requestFocus()
        backward()
    }

    /** The card of what is chosen in a list below it; another one's takes its place. */
    fun card(page: Page) {
        (layers.lastOrNull() as? Page)?.takeIf { it.low }?.leave()
        page.under = layers.lastOrNull() as? Sheet
        lay(page)
    }

    fun away(layer: View) {
        (layers.lastOrNull() as? Page)?.takeIf { it.low && it !== layer }?.leave()   // a list takes its card with it
        screen.removeView(layer)
        layers.remove(layer)
        backward()
    }

    fun showSettings() = Settings(this).open()

    // MARK: what the menu does

    fun bookmark(on: Boolean) {
        if (url.isEmpty()) return
        Core.ask("bookmark", "url" to url, "title" to front.name, "on" to on)
        newTab.fill()
        note(Core.word(if (on) "Bookmarked" else "Bookmark removed"))
    }

    fun share() {
        if (url.isEmpty()) return
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url).putExtra(Intent.EXTRA_TITLE, front.name)
        startActivity(Intent.createChooser(send, null))
    }

    /** The finder takes the bar's place; the page's matches are marked as one types. */
    fun find() {
        shrink(false)
        bar.visibility = View.INVISIBLE
        finder.visibility = View.VISIBLE
        val looking = finder.getChildAt(0) as EditText
        looking.setText("")
        looking.requestFocus()
        window.insetsController?.show(WindowInsets.Type.ime())
        backward()
    }

    private fun look(text: String) {
        if (text.isEmpty()) { page?.clearMatches(); found.text = ""; return }
        page?.findAllAsync(text, 0) { _, all, _ -> runOnUiThread { found.text = if (all > 0) all.toString() else "0" } }
    }

    private fun endFind() {
        page?.clearMatches()
        finder.visibility = View.GONE
        bar.visibility = View.VISIBLE
        stopEditing()
        backward()
    }

    /** The article alone; asked again, the page as it was. */
    fun read() {
        val tab = front
        val view = tab.view ?: return
        if (tab.reading) { view.reload(); return }
        view.evaluateJavascript("var readerLook = 'system';\n" + Core.ask("reader").optString("text")) { said ->
            runOnUiThread {
                tab.reading = said?.trim('"') == "read"
                if (!tab.reading) note(Core.word("This page has no article to read."))
            }
        }
    }

    /** One of the two switches of the site in front; how it stands after. */
    fun turn(what: String, on: Boolean): Boolean {
        if (url.isEmpty()) return !on
        if (what == "dusk" && on && !prefs.optBoolean("dusk")) { note(Core.word("Turn on Darken pages in Settings › Appearance")); return false }
        if (what == "shield" && on && !prefs.optBoolean("shield")) set("shield", true)   // off everywhere: the one press means it
        Core.ask("set site", "url" to url, "what" to what, "on" to on)
        prefs = Core.ask("settings")
        if (what == "shield") shield() else {
            tabs.forEach(::dusk)
            if (on && !Look.dark) note(Core.word("In dark mode, pages with no dark look of their own are darkened"))
        }
        return on
    }

    /** The ad blocker made again for what is now left alone, and the page in front loaded under it. */
    fun shield() {
        val rules = Core.ask("page").getString("shield")
        fun put(made: UserContent.Filter?) {
            filter = made
            for (tab in tabs) tab.content?.setFilter(made)
            page?.reload()
        }
        if (rules.isEmpty()) return put(null)   // off everywhere
        UserContent.compileFilter(filesDir.resolve("shield").path, "shield", rules) { made, _ -> runOnUiThread { put(made) } }
    }


    /** Darkens a light page at night, as the desktop does: not one dark by itself, or whose site is left alone. */
    private fun dusk(tab: Tab) {
        val view = tab.view ?: return
        if (!tab.shown || tab.reading || tab.url.isEmpty()) return
        val on = Look.dark && Core.ask("site", "url" to tab.url).optBoolean("dusk")
        if (!on && !tab.dusky) return
        tab.dusky = on
        view.evaluateJavascript("window.__searchDusk && (__searchDusk(false), $on && __searchDusk(true))") {}
    }

    /** A setting changed, and what it changes on the screen; what the core refused, and why. */
    fun set(name: String, value: Any): String? {
        val said = Core.ask("set", "name" to name, "value" to value)
        settled(name)
        return said.optString("no").ifEmpty { null }
    }

    fun settled(name: String?) {
        prefs = Core.ask("settings")
        when (name) {
            "theme" -> { Look.dark = night(); wear() }
            "text_size", "easy_read", "calm" -> { ease(); wear(); tabs.forEach(::eased) }
            "dusk", "wall", "wall_value", "wall_strength", "wall_behind", "private_look" -> { grid.dress(); tabs.forEach(::dusk) }
            "page_card", "bar" -> { shrink(false); place() }
            "shield" -> shield()
            "passkey_password" -> vault.keepPasskeyKey()
            "passwords" -> { vault.keepPasskeyKey(); anew() }
        }
        render()
    }

    /** Light or dark, or larger words: everything on the screen dressed again, and the pages told. */
    private fun wear() {
        Look.dark = night()
        colour()
        grid.dress()
        offers.dress()
        render()
        for (layer in layers) (layer as? Sheet)?.wear()
        tabs.forEach(::dusk)
    }

    /** Settings' text size, easier reading and fewer distractions, for the app. */
    private fun ease() {
        Look.scale = Look.sizes[prefs.optString("text_size")] ?: 1f
        Look.calm = prefs.optBoolean("calm")
    }

    /** ...and for a page: larger text, the plain font, and nothing that moves or plays by itself. */
    private fun eased(tab: Tab) {
        val view = tab.view ?: return
        view.settings.textZoom = (Look.scale * 100).toInt()
        view.settings.mediaPlaybackRequiresUserGesture = Look.calm
        view.evaluateJavascript("window.__antarjalaEase && __antarjalaEase(${prefs.optBoolean("easy_read")}, ${Look.calm}, 100)") {}
    }

    /** Cookies, storage and the cache of every site, of the regular tabs and the private ones. */
    fun clearData(then: () -> Unit) {
        val all = java.util.EnumSet.allOf(org.wpewebkit.wpeview.WebsiteDataType::class.java)
        val contexts = listOfNotNull((application as App).web, (application as App).apart)
        var left = contexts.size
        for (one in contexts) one.clearWebsiteData(all) { runOnUiThread { if (--left == 0) then() } }
    }

    /** A picture of one's own behind a blank tab: the system's picker gives the app the one chosen, and nothing else. */
    fun pick() {
        val ask = if (Build.VERSION.SDK_INT >= 33) Intent(android.provider.MediaStore.ACTION_PICK_IMAGES)
            else Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE)
        @Suppress("DEPRECATION") startActivityForResult(ask, PICK)
    }

    @Deprecated("the system still calls it")
    override fun onActivityResult(asked: Int, result: Int, data: Intent?) {
        @Suppress("DEPRECATION") super.onActivityResult(asked, result, data)
        val from = data?.data
        if (asked != PICK || result != RESULT_OK || from == null) return
        Thread {
            // As large as the screen needs, and no more.
            val bytes = runCatching {
                val image = android.graphics.ImageDecoder.decodeBitmap(android.graphics.ImageDecoder.createSource(contentResolver, from)) { decoder, info, _ ->
                    val k = minOf(1.0, 2800.0 / maxOf(info.size.width, info.size.height))
                    decoder.setTargetSize((info.size.width * k).toInt(), (info.size.height * k).toInt())
                    decoder.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE
                }
                java.io.ByteArrayOutputStream().also { image.compress(android.graphics.Bitmap.CompressFormat.JPEG, 85, it) }.toByteArray()
            }.getOrNull() ?: return@Thread
            runOnUiThread { hang(bytes) }
        }.start()
    }

    fun hang(picture: ByteArray) {
        home.resolve(Wall.FILE).writeBytes(picture)
        Core.ask("set", "name" to "wall_value", "value" to Wall.FILE)
        set("wall", "picture")
        for (layer in layers) (layer as? Page)?.refresh()
    }


    /** History taken away: one address, or from one moment to before another. */
    fun forget(vararg what: Pair<String, Any?>, then: () -> Unit) {
        Core.ask("forget", *what)
        then()
    }

    // MARK: what is offered while one types

    private fun offer() {
        val text = field.text.toString()
        val before = typed
        typed = text
        // Before a letter, or with the address as it was: the pages last seen.
        val fresh = text.isBlank() || (text == Core.ask("editable", "url" to url).optString("text") && before.isEmpty())
        // The rest of an address is put after one more letter at the end; not after a paste, or a letter taken back.
        val grown = !fresh && text.length == before.length + 1 && text.startsWith(before) && field.selectionEnd == text.length
        val open = tabs.withIndex().filter { it.value !== front && it.value.secret == front.secret && it.value.url.isNotEmpty() }
        val known = JSONArray(open.map { JSONObject().put("id", it.index).put("url", it.value.url).put("title", it.value.name) })
        if (fresh) typed = ""
        val said = Core.ask("suggest", "text" to if (fresh) "" else text, "tabs" to known, "here" to url)
        var whole = false
        val rest = said.optString("whole")
        if (grown && !said.isNull("whole") && rest.length > text.length) {
            filling = true
            field.text.append(rest, text.length, rest.length)   // setText would start the keyboard over, and it can lose the next letter
            field.setSelection(text.length, field.length())
            filling = false
            whole = true
        }
        val all = tabs.toList()
        offers.show(said, text, whole) { pick ->
            stopEditing()
            when (pick) {
                is Offers.Pick.Tab -> all.getOrNull(pick.n)?.takeIf { it in tabs }?.let {
                    val was = front
                    bring(it)
                    if (was.blank) close(was)   // it was only opened to find this
                }
                is Offers.Pick.Page -> load(pick.url)
            }
        }
    }

    // MARK: where the bar sits

    val above get() = Look.door || prefs.optString("bar") == "top"

    /** The bar below the page or above it, and the page as a card or from edge to edge. */
    fun place() {
        root.removeView(dock)
        root.removeView(middle)
        root.removeView(foot)
        val bar = LinearLayout.LayoutParams(MATCH_PARENT, dp(if (small) 32 else 56))
        val pages = LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f)
        if (above) { root.addView(dock, bar); root.addView(middle, pages) } else { root.addView(middle, pages); root.addView(dock, bar) }
        if (Look.door) root.addView(foot, LinearLayout.LayoutParams(MATCH_PARENT, dp(56)))
        edge.above = above
        edge.visibility = if (prefs.optBoolean("page_card", true)) View.VISIBLE else View.GONE
        (offers.layoutParams as FrameLayout.LayoutParams).gravity = if (above) Gravity.TOP else Gravity.BOTTOM
        offers.requestLayout()
        screen.requestApplyInsets()
    }

    // MARK: the strip

    /** Down by a good part of a line or two: one reads. Up by as much, or at the top: one looks for the bar. */
    fun moved(y: Int, end: Int) {
        if (y > end && y > 0) return   // past the end it only springs back
        if ((y - seen) * (seen - turned) < 0) turned = seen
        seen = y
        if (y <= 0 || turned - y > 48) shrink(false) else if (y - turned > 48 && end > 200) shrink(true)
    }

    fun shrink(to: Boolean) {
        val touch = getSystemService(android.view.accessibility.AccessibilityManager::class.java).isTouchExplorationEnabled
        val now = to && !above && !field.isFocused && grid.visibility != View.VISIBLE && !front.blank && front.lost == null && layers.isEmpty() &&
            finder.visibility != View.VISIBLE && !touch
        if (now == small) return
        small = now
        turned = seen
        strip.text = Menu.named(Core.ask("host", "url" to url).optString("text"))
        strip.visibility = if (now) View.VISIBLE else View.GONE
        bar.visibility = if (now) View.INVISIBLE else View.VISIBLE
        dock.layoutParams = (dock.layoutParams as LinearLayout.LayoutParams).apply { height = dp(if (now) 32 else 56) }
    }

    // A press anywhere but the address ends the editing of it.
    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (event.action == MotionEvent.ACTION_DOWN && field.isFocused) {
            fun on(v: View): Boolean {
                if (v.visibility != View.VISIBLE) return false
                val at = IntArray(2).also(v::getLocationInWindow)
                return event.x >= at[0] && event.x < at[0] + v.width && event.y >= at[1] && event.y < at[1] + v.height
            }
            if (!on(dock) && !on(offers)) stopEditing()
        }
        return super.dispatchTouchEvent(event)
    }

    /** The page is a card, as on the desktop: round where it meets the bar, with a line one pixel fine around it. */
    inner class Edge : View(this) {
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
        private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 1f }
        private val round = dp(16).toFloat()
        var above = false
            set(v) { field = v; invalidate() }

        fun colour(frame: Int, hair: Int) { fill.color = frame; line.color = hair; invalidate() }

        private fun card(by: Float) = Path().apply {
            addRoundRect(by, -round, width - by, height - by, round, round, Path.Direction.CW)
        }

        // Painted over the page, which is on a surface of its own and cannot be cut.
        override fun onDraw(canvas: Canvas) {
            if (Look.door) {   // a card on all sides
                val whole = Path().apply { addRect(0f, 0f, width.toFloat(), height.toFloat(), Path.Direction.CW) }
                val card = Path().apply { addRoundRect(0.5f, 0.5f, width - 0.5f, height - 0.5f, round, round, Path.Direction.CW) }
                whole.op(card, Path.Op.DIFFERENCE)
                canvas.drawPath(whole, fill)
                canvas.drawPath(card, line)
                return
            }
            if (above) canvas.scale(1f, -1f, width / 2f, height / 2f)   // round where it meets the bar, above
            val corners = Path().apply { addRect(0f, height - round, width.toFloat(), height.toFloat(), Path.Direction.CW) }
            corners.op(card(0f), Path.Op.DIFFERENCE)
            canvas.drawPath(corners, fill)
            canvas.drawPath(card(0.5f), line)
            canvas.drawLine(0f, 0.5f, width.toFloat(), 0.5f, line)
        }
    }
}

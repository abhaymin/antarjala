package antarjala.phone

import android.app.Activity
import android.content.Intent
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.system.Os
import android.text.InputType
import android.text.TextUtils
import android.util.Log
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.Window
import android.view.WindowInsets
import android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
import android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import java.util.Locale
import org.wpewebkit.WPEApplication
import org.wpewebkit.wpeview.UserContent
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
}

/** One screen: the page, and the bar below it, which is the site's name or, once tapped, its address. */
class MainActivity : Activity() {
    lateinit var page: WebView
    lateinit var content: UserContent
    lateinit var field: EditText
    lateinit var reload: Button
    private lateinit var root: LinearLayout
    val heard = ArrayList<String>()
    var filter: UserContent.Filter? = null
    var url = ""
    private var held: String? = null
    private var settled = false

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        Core.ask("open", "dir" to filesDir.resolve("antarjala").path, "lang" to Locale.getDefault().toLanguageTag())
        build()
        colour()

        val scripts = Core.ask("page")
        content = UserContent(page.page!!)
        content.addMessageHandler("proof") { heard += it }
        content.addScript(scripts.getString("bridge"), true, false)
        content.addScript(scripts.getString("page"), true, true)
        // A page waits for the ad blocker; one that could not be made is said so, and pages load without it.
        // ponytail: compiled at every start; load the saved one once the list is long enough to be felt.
        val shield = filesDir.resolve("shield").path
        UserContent.compileFilter(shield, "shield", scripts.getString("shield")) { made, why ->
            if (made == null) Log.e("Antarjala", "No ad blocking: $why")
            filter = made
            content.setFilter(made)
            settled = true
            held?.let { page.loadUrl(it) }
        }
        // Starts the page's process now, not at the first address: after an install it unpacks its media plugins.
        page.loadUrl("about:blank")
        take(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        take(intent)
    }

    private fun take(intent: Intent) {
        if (intent.action == Intent.ACTION_VIEW) intent.dataString?.let(::load)
        if (BuildConfig.SELFTEST) intent.getStringExtra("script")?.let { Script(this, it).run() }
    }

    fun load(to: String) {
        reload.visibility = View.GONE
        if (settled) page.loadUrl(to) else held = to
    }

    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()

    private fun build() {
        page = WebView(this, (application as App).web)
        page.webViewClient = object : WebViewClient() {
            override fun onPageStarted(view: WebView, to: String) = at(to)
            override fun doUpdateVisitedHistory(view: WebView, to: String, isReload: Boolean) = at(to)
            override fun onWebProcessTerminated(view: WebView, reason: Int) { reload.visibility = View.VISIBLE }
        }
        reload = Button(this).apply {
            text = Core.word("Reload")
            isAllCaps = false
            visibility = View.GONE
            setOnClickListener { visibility = View.GONE; page.reload() }
        }
        field = EditText(this).apply {
            hint = Core.word("Search or enter address")
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            imeOptions = EditorInfo.IME_ACTION_GO or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            maxLines = 1
            minHeight = dp(48)
            gravity = Gravity.CENTER
            setPadding(dp(20), 0, dp(20), 0)
            setSelectAllOnFocus(true)
            // The keyboard is asked for: Android 17 leaves it away when the tap that brings the focus also selects the text.
            setOnFocusChangeListener { _, on -> name(); if (on) post(::keyboard) }
            setOnClickListener { keyboard() }
            setOnEditorActionListener { _, _, _ -> go(); true }
        }
        val middle = FrameLayout(this)
        middle.addView(page, MATCH_PARENT, MATCH_PARENT)
        middle.addView(reload, FrameLayout.LayoutParams(WRAP_CONTENT, dp(48), Gravity.CENTER))
        root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            defaultFocusHighlightEnabled = false
            isFocusableInTouchMode = true   // takes the focus when the address gives it up
            addView(middle, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            addView(field, LinearLayout.LayoutParams(MATCH_PARENT, dp(48)).apply { setMargins(dp(12), dp(8), dp(12), dp(8)) })
            setOnApplyWindowInsetsListener { view, insets ->
                val edge = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
                view.setPadding(edge.left, edge.top, edge.right, edge.bottom)
                WindowInsets.CONSUMED
            }
        }
        requestWindowFeature(Window.FEATURE_NO_TITLE)
        window.setDecorFitsSystemWindows(false)
        setContentView(root)
        root.requestFocus()
    }

    override fun onConfigurationChanged(new: Configuration) {
        super.onConfigurationChanged(new)
        colour()
    }

    /** The desktop's greys (src/view.rs, `pal`). */
    private fun colour() {
        val dark = resources.configuration.isNightModeActive
        fun grey(light: Int, night: Int) = (if (dark) night else light).let { 0xff shl 24 or (it * 0x010101) }
        val ground = grey(0xff, 0x1c)
        val ink = grey(0x17, 0xed)
        val wash = grey(0xe7, 0x2d)
        root.setBackgroundColor(ground)
        field.setTextColor(ink)
        field.setHintTextColor(grey(0x5c, 0xa6))
        field.background = GradientDrawable().apply { cornerRadius = dp(24).toFloat(); setColor(wash) }
        reload.setTextColor(ink)
        reload.backgroundTintList = ColorStateList.valueOf(wash)
        window.statusBarColor = ground
        window.navigationBarColor = ground
        window.isNavigationBarContrastEnforced = false
        val bars = APPEARANCE_LIGHT_STATUS_BARS or APPEARANCE_LIGHT_NAVIGATION_BARS
        window.insetsController?.setSystemBarsAppearance(if (dark) 0 else bars, bars)
    }

    private fun at(to: String) {
        url = if (to == "about:blank") "" else to
        // Before the first address it is the app's ground that shows. The page's own is WebKit's to choose: white, or
        // dark where the page says it can be, and never ours, which would put a plain page's black text on our dark.
        page.visibility = if (url.isEmpty()) View.INVISIBLE else View.VISIBLE
        if (!field.isFocused) name()
    }

    /** The site's name, or the whole address while it is being edited. */
    private fun name() {
        val editing = field.isFocused
        field.gravity = if (editing) Gravity.CENTER_VERTICAL or Gravity.START else Gravity.CENTER
        field.ellipsize = if (editing) null else TextUtils.TruncateAt.END
        field.setText(if (url.isEmpty()) "" else Core.ask(if (editing) "editable" else "host", "url" to url).optString("text"))
        if (editing) field.selectAll()
    }

    private fun go() {
        val to = Core.ask("go", "text" to field.text.toString()).optString("url")
        if (to.isEmpty()) return
        stopEditing()
        load(to)
    }

    private fun keyboard() { window.insetsController?.show(WindowInsets.Type.ime()) }

    private fun stopEditing() {
        root.requestFocus()
        window.insetsController?.hide(WindowInsets.Type.ime())
    }

    // A press anywhere but the address ends the editing of it.
    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (event.action == MotionEvent.ACTION_DOWN && field.isFocused) {
            val at = IntArray(2).also(field::getLocationInWindow)
            if (event.y < at[1]) stopEditing()
        }
        return super.dispatchTouchEvent(event)
    }
}

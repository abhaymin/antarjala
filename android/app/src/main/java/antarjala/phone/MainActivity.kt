package antarjala.phone

import android.app.Activity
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
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import java.util.Locale
import kotlin.math.min
import kotlin.math.roundToInt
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
}

/** One screen: the page, and the bar below it: Back, and the site's name or, once tapped, its address. */
class MainActivity : Activity() {
    lateinit var page: WebView
    lateinit var content: UserContent
    lateinit var field: EditText
    lateinit var reload: Button
    lateinit var back: ImageButton
    private lateinit var said: TextView
    private lateinit var room: ScrollView   // over the page, so it is there only while it has something to say
    private lateinit var clear: ImageButton
    lateinit var line: ProgressBar   // across the top of the page while it loads, as on the iPhone
    private lateinit var root: LinearLayout
    lateinit var bar: LinearLayout
    private lateinit var middle: FrameLayout
    private lateinit var edge: Edge
    private lateinit var resting: InsetDrawable
    private lateinit var edited: InsetDrawable
    private var goesBack = false
    val heard = ArrayList<String>()
    var filter: UserContent.Filter? = null
    var url = ""
    private var held: String? = null
    private var open: String? = null   // from the moment it is asked for
    private var settled = false
    private var lost: String? = null   // the address that could not be opened, while the card says so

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
        // Asked by a script and not by a blank page, which Back would lead to.
        page.evaluateJavascript("0") {}
        at("")
        // Made again, as after a change of language: the page that was open, and not the link that once opened the app.
        if (state == null) take(intent) else state.getString("open")?.let(::load)
    }

    // ponytail: the address alone; its history comes with session.json, which the app's tabs are kept in.
    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        state.putString("open", open)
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
        quiet()
        open = to
        if (settled) page.loadUrl(to) else held = to
    }

    private fun quiet() {
        lost = null
        said.visibility = View.GONE
        room.visibility = View.GONE
    }

    /** Shown from the start of a load to its end; it fades in and out, and moves without easing when motion is off. */
    private fun loading(progress: Int) {
        val on = progress in 1..99
        if (on && line.alpha == 0f) line.setProgress(0, false)
        line.setProgress(progress, on && android.animation.ValueAnimator.areAnimatorsEnabled())
        line.animate().alpha(if (on) 1f else 0f).setDuration(200)
    }

    private fun dp(n: Int) = (n * resources.displayMetrics.density).roundToInt()

    private fun build() {
        page = WebView(this, (application as App).web)
        page.webViewClient = object : WebViewClient() {
            override fun onPageStarted(view: WebView, to: String) = at(to, page.visibility == View.VISIBLE || url.isEmpty())
            override fun doUpdateVisitedHistory(view: WebView, to: String, isReload: Boolean) = at(to)
            override fun onWebProcessTerminated(view: WebView, reason: Int) { room.visibility = View.VISIBLE }

            // The engine has a page of its own for this, in English alone. The card says it instead, and the engine's
            // stays below, unseen: Back leads from it to the page before. (It says nothing of a load that was stopped.)
            override fun onReceivedError(view: WebView, request: WPEResourceRequest, error: WPEResourceError) {
                if (!request.isForMainFrame) return
                val to = request.url.toString()
                lost = to
                // Kept apart: why may read the other way.
                said.text = Core.word("The page couldn't open: {why}").replace("{why}", "\u2068${error.description}\u2069")
                said.visibility = View.VISIBLE
                room.visibility = View.VISIBLE
                loading(100)
                at(to)
            }
        }
        page.setWebChromeClient(object : WebChromeClient() {
            override fun onProgressChanged(view: WebView, progress: Int) = loading(progress)
        })
        line = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply { alpha = 0f; max = 100 }
        reload = Button(this).apply {
            text = Core.word("Reload")
            isAllCaps = false
            setOnClickListener { quiet(); page.reload() }   // not asked for anew, which Back would stop at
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
            setOnFocusChangeListener { _, on -> name(); backward(); editing(); if (on) post(::keyboard) }
            addOnLayoutChangeListener { _, l, _, r, _, wasL, _, wasR, _ -> if (r - l != wasR - wasL) post { if (!isFocused) name() } }
            setOnClickListener { keyboard() }
            setOnEditorActionListener { _, _, _ -> go(); true }
        }
        back = ImageButton(this).apply {
            setImageResource(R.drawable.back)
            background = null
            contentDescription = Core.word("Back")
            setOnClickListener { page.goBack() }
        }
        clear = ImageButton(this).apply {
            setImageResource(R.drawable.clear)
            background = null
            contentDescription = Core.word("Clear the address")
            visibility = View.GONE
            setOnClickListener { field.text.clear() }
        }
        edge = Edge()
        middle = FrameLayout(this)
        middle.addView(page, MATCH_PARENT, MATCH_PARENT)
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
            addView(back, LinearLayout.LayoutParams(dp(48), dp(48)).apply { marginStart = dp(8) })
            addView(FrameLayout(context).apply {
                addView(field, MATCH_PARENT, MATCH_PARENT)
                addView(clear, FrameLayout.LayoutParams(dp(48), dp(48), Gravity.END))
            }, LinearLayout.LayoutParams(0, dp(48), 1f).apply { marginStart = dp(8); marginEnd = dp(16) })
        }
        root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            defaultFocusHighlightEnabled = false
            isFocusableInTouchMode = true   // takes the focus when the address gives it up
            addView(middle, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            addView(bar, LinearLayout.LayoutParams(MATCH_PARENT, dp(56)))
        }
        // The keyboard lifts the bar over a page that keeps its size. Only for a field of the page is the page made smaller.
        var moving = false
        fun lift(insets: WindowInsets) {
            bar.translationY = -(keyboard(insets) - root.paddingBottom).coerceAtLeast(0).toFloat()
        }
        root.setOnApplyWindowInsetsListener { view, insets ->
            val edge = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            val pages = !field.isFocused && page.inputFieldType != InputType.TYPE_NULL
            view.setPadding(edge.left, edge.top, edge.right, if (pages) maxOf(edge.bottom, keyboard(insets)) else edge.bottom)
            if (!moving) lift(insets)
            WindowInsets.CONSUMED
        }
        root.setWindowInsetsAnimationCallback(object : WindowInsetsAnimation.Callback(DISPATCH_MODE_STOP) {
            override fun onPrepare(animation: WindowInsetsAnimation) { moving = true }
            override fun onProgress(insets: WindowInsets, running: List<WindowInsetsAnimation>) = insets.also(::lift)
            override fun onEnd(animation: WindowInsetsAnimation) { moving = false; root.requestApplyInsets() }
        })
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
        val frame = grey(0xf4, 0x13)
        val ink = grey(0x17, 0xed)
        val wash = grey(0xe7, 0x2d)
        root.setBackgroundColor(frame)
        bar.setBackgroundColor(frame)
        edge.colour(frame, grey(0xe8, 0x33))
        middle.setBackgroundColor(ground)
        back.imageTintList = ColorStateList.valueOf(ink)
        // The bar's text grows with the phone's, up to 1.3 times, and then stops: the bar has one line.
        field.setTextSize(COMPLEX_UNIT_PX, dp(16) * min(resources.configuration.fontScale, 1.3f))
        field.setTextColor(ink)
        field.setHintTextColor(grey(0x5c, 0xa6))
        fun look(shape: GradientDrawable.() -> Unit): InsetDrawable {
            val spare = dp(48) - dp(40)   // 40 to see, 48 to touch
            return InsetDrawable(GradientDrawable().apply { cornerRadius = dp(16).toFloat(); shape() }, 0, spare - spare / 2, 0, spare / 2)
        }
        resting = look { setColor(wash) }
        edited = look { setColor(ground); setStroke(dp(2), ink) }
        clear.imageTintList = ColorStateList.valueOf(ink)
        line.progressTintList = ColorStateList.valueOf(ink)
        line.progressBackgroundTintList = ColorStateList.valueOf(0)
        editing()
        said.setTextColor(grey(0x5c, 0xa6))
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
        back.visibility = if (on) View.GONE else View.VISIBLE
        clear.visibility = if (on) View.VISIBLE else View.GONE
        (field.parent as View).layoutParams = LinearLayout.LayoutParams(0, dp(48), 1f).apply { marginStart = dp(8); marginEnd = dp(if (on) 8 else 16) }
        field.background = if (on) edited else resting
        field.setPaddingRelative(dp(16), 0, dp(if (on) 48 else 16), 0)
    }

    /** Where the page is. One that takes the place of a failed one is shown once the first of it is here. */
    private fun at(to: String, shown: Boolean = true) {
        if (lost != null && to != lost) quiet()
        url = if (to == "about:blank") "" else to
        if (url.isNotEmpty()) open = url
        // Before the first address it is the app's ground that shows. The page's own is WebKit's to choose: white, or
        // dark where the page says it can be, and never ours, which would put a plain page's black text on our dark.
        page.visibility = if (url.isEmpty() || lost != null || !shown) View.INVISIBLE else View.VISIBLE
        if (!field.isFocused) name()
        backward()
    }

    // Back ends the editing of the address, then goes back a page, then leaves the app, as the system would.
    private fun stepBack() { if (field.isFocused) stopEditing() else page.goBack() }

    @Deprecated("Android 12") override fun onBackPressed() {
        @Suppress("DEPRECATION") if (field.isFocused || page.canGoBack()) stepBack() else super.onBackPressed()
    }

    private val backStep by lazy { OnBackInvokedCallback(::stepBack) }

    /** Android 13 and later ask beforehand whether Back is ours, to show what it leads to. */
    private fun backward() {
        back.isEnabled = page.canGoBack()
        back.alpha = if (back.isEnabled) 1f else 0.4f
        val ours = back.isEnabled || field.isFocused
        if (Build.VERSION.SDK_INT < 33 || ours == goesBack) return
        goesBack = ours
        if (ours) onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, backStep)
        else onBackInvokedDispatcher.unregisterOnBackInvokedCallback(backStep)
    }

    /** The site's name, or the whole address while it is being edited. */
    private fun name() {
        val editing = field.isFocused
        field.gravity = if (editing) Gravity.CENTER_VERTICAL or Gravity.START else Gravity.CENTER
        val text = if (url.isEmpty()) "" else Core.ask(if (editing) "editable" else "host", "url" to url).optString("text")
        // A name too long loses its beginning: its end says whose site it is. (A field that can be edited won't by itself.)
        val room = field.width - 2 * dp(16)
        field.setText(if (editing || room <= 0) text else TextUtils.ellipsize(text, field.paint, room.toFloat(), TextUtils.TruncateAt.START))
        if (editing) field.selectAll()
    }

    private fun go() {
        val to = Core.ask("go", "text" to field.text.toString()).optString("url")
        if (to.isEmpty()) return
        stopEditing()
        load(to)
    }

    private fun keyboard(insets: WindowInsets) = insets.getInsets(WindowInsets.Type.ime()).bottom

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

    /** The page is a card, as on the desktop: round where it meets the bar, with a line one pixel fine around it. */
    private inner class Edge : View(this) {
        private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
        private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 1f }
        private val round = dp(16).toFloat()

        fun colour(frame: Int, hair: Int) { fill.color = frame; line.color = hair; invalidate() }

        private fun card(by: Float) = Path().apply {
            addRoundRect(by, -round, width - by, height - by, round, round, Path.Direction.CW)
        }

        // Painted over the page, which is on a surface of its own and cannot be cut.
        override fun onDraw(canvas: Canvas) {
            val corners = Path().apply { addRect(0f, height - round, width.toFloat(), height.toFloat(), Path.Direction.CW) }
            corners.op(card(0f), Path.Op.DIFFERENCE)
            canvas.drawPath(corners, fill)
            canvas.drawPath(card(0.5f), line)
            canvas.drawLine(0f, 0.5f, width.toFloat(), 0.5f, line)
        }
    }
}

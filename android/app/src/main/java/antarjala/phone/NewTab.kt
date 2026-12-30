package antarjala.phone

import android.annotation.SuppressLint
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.GridLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.PopupMenu
import android.widget.ScrollView
import antarjala.phone.Look.dp
import java.io.File
import org.json.JSONObject
import kotlin.math.cos
import kotlin.math.sin

/** The backgrounds, as the iPhone and the desktop have them (ios/Settings.swift, Wall). */
object Wall {
    class One(val id: String, val name: String, val top: Int, val end: Int, val dark: Boolean)
    val all = listOf(
        One("wheat", "Wheat", 0xfff8ee, 0xfedab8, false), One("melon", "Melon", 0xfef2dc, 0xffc98f, false),
        One("lagoon", "Lagoon", 0xd5e3e3, 0x7799a5, false), One("tide", "Tide", 0x82c0cc, 0x16697a, true),
        One("seaweed", "Seaweed", 0x254a50, 0x0e1f22, true), One("noir", "Noir", 0x1e1e1e, 0x0b0b0b, true),
    )
    /** The desktop's one-press colours (src/view.rs, SWATCHES). */
    val swatches = listOf(
        "#D5E3E3" to "Silver lake", "#7799A5" to "Lagoon", "#254A50" to "Seaweed", "#FEF2DC" to "Wheat", "#FEDAB8" to "Melon",
        "#FFF8EE" to "Cream", "#EDE7E3" to "Stone", "#FFA62B" to "Amber", "#131313" to "Noir",
    )
    const val FILE = "wall.jpg"

    fun hex(text: String): Int? = text.trim().trimStart('#').takeIf { it.length == 6 }?.toIntOrNull(16)
    fun light(c: Int) = (0.2126 * (c shr 16 and 255) + 0.7152 * (c shr 8 and 255) + 0.0722 * (c and 255)) / 255
    fun colour(c: Int, dim: Double = 1.0, alpha: Double = 1.0): Int {
        fun part(shift: Int) = ((c shr shift and 255) * dim).toInt()
        return ((alpha * 255).toInt() shl 24) or (part(16) shl 16) or (part(8) shl 8) or part(0)
    }
}

/**
 * A background as the desktop draws it: none, a colour, a gradient or a picture, under a veil of the plain ground as
 * strong as the strength leaves it. By night a light colour is only a tint. A private tab's is noir.
 */
class Backdrop(c: android.content.Context) : View(c) {
    var dark = false
        private set
    var wearing = ""
        private set
    private var top = 0
    private var end = 0
    private var veil = 0
    var picture: android.graphics.Bitmap? = null
        private set
    private val paint = Paint()

    fun dress(prefs: JSONObject, night: Boolean, secret: Boolean, dir: File) {
        val kind = if (secret) "gradient" else prefs.optString("wall", "gradient")
        val value = if (secret) "noir" else prefs.optString("wall_value")
        val strength = if (secret) 1.0 else prefs.optDouble("wall_strength", 1.0)
        val ground = if (night) 0x1c1c1c else 0xffffff
        var (t, e, light) = Triple(ground, ground, Wall.light(ground))
        picture = null
        when (kind) {
            "colour" -> Wall.hex(value)?.let { t = it; e = it; light = Wall.light(it) }
            "gradient" -> (Wall.all.firstOrNull { it.id == value } ?: Wall.all[0]).let { t = it.top; e = it.end; light = if (it.dark) 0.2 else 0.8 }
            "picture" -> picture = BitmapFactory.decodeFile(File(dir, Wall.FILE).path)?.also { light = 0.5 }
        }
        val dim = if (night && light >= 0.5 && kind != "none") 0.16 else 1.0
        if (dim < 1) light *= 0.16
        light = light * strength + Wall.light(ground) * (1 - strength)
        dark = secret || light < 0.5
        top = Wall.colour(t, dim)
        end = Wall.colour(e, dim)
        val over = if (picture == null) 1 - strength else 1 - strength * (if (night) 0.5 else 0.75)
        veil = if (over < 0.01) 0 else if (picture == null) Wall.colour(ground, alpha = over) else Wall.colour(if (dark) 0 else 0xffffff, alpha = over)
        wearing = "$kind $value $strength veil ${(over * 100).toInt()}"
        invalidate()
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        // The desktop's 160 degrees, as CSS draws them: the line runs corner to corner's width.
        val a = Math.toRadians(160.0)
        val (vx, vy) = sin(a).toFloat() to -cos(a).toFloat()
        val half = (kotlin.math.abs(w * vx) + kotlin.math.abs(h * vy)) / 2
        paint.shader = LinearGradient(w / 2 - vx * half, h / 2 - vy * half, w / 2 + vx * half, h / 2 + vy * half, top, end, Shader.TileMode.CLAMP)
        canvas.drawRect(0f, 0f, w, h, paint)
        paint.shader = null
        picture?.let { p ->
            val by = maxOf(w / p.width, h / p.height)
            canvas.save()
            canvas.translate((w - p.width * by) / 2, (h - p.height * by) / 2)
            canvas.scale(by, by)
            canvas.drawBitmap(p, 0f, 0f, null)
            canvas.restore()
        }
        if (veil != 0) { paint.color = veil; canvas.drawRect(0f, 0f, w, h, paint) }
    }
}

/**
 * The new tab: a background, and the sites of the bookmarks' Home folder within the thumb's reach.
 * Jñānadvāra's has a doorway with a lamp in it, where one asks, and the sites in a list below.
 */
@SuppressLint("ViewConstructor")
class NewTab(private val app: MainActivity) : FrameLayout(app) {
    val backdrop = Backdrop(app)
    private val tiles = GridLayout(app)
    private val heading = Look.text(app, "", 24f, weight = 600)
    private val hint = Look.text(app, "", 14f)
    /** The doorway's place to ask, for the test. */
    var asks: View? = null
        private set
    var names = ""
        private set

    init {
        addView(backdrop, MATCH_PARENT, MATCH_PARENT)
        val inside = LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(app.dp(16), app.dp(16), app.dp(16), app.dp(32))
            if (Look.door) addView(doorway(), LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(12); bottomMargin = app.dp(16) })
            addView(heading)
            addView(hint, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(4) })
            // Few tiles lie at the bottom, near the thumb; many fill it and scroll.
            if (!Look.door) addView(View(app), LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
            addView(tiles, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        }
        addView(ScrollView(app).apply { isFillViewport = true; addView(inside, MATCH_PARENT, WRAP_CONTENT) }, MATCH_PARENT, MATCH_PARENT)
        heading.isAccessibilityHeading = true
        fill()
    }

    /** A door of the icon's green, lit from within, on any background; what is pressed in it is the address. */
    private fun doorway(): View {
        val across = minOf(app.resources.displayMetrics.widthPixels - app.dp(64), app.dp(300))
        val ask = Look.text(app, Core.word("Search or enter address"), 16f, Look.GREEN, lines = 2).apply {
            gravity = Gravity.CENTER_VERTICAL
            background = Look.pressable(app, Look.CREAM, 12)
            setPadding(app.dp(12), 0, app.dp(12), 0)
            minHeight = app.dp(48)
            setCompoundDrawablesRelative(app.getDrawable(R.drawable.search)!!.mutate().apply { setTint(Look.GREEN); setBounds(0, 0, app.dp(20), app.dp(20)) }, null, null, null)
            compoundDrawablePadding = app.dp(8)
            setOnClickListener { app.edit() }
        }
        val round = across / 2f
        val foot = app.dp(14).toFloat()
        val radii = floatArrayOf(round, round, round, round, foot, foot, foot, foot)
        val wall = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(0xff0b2c25.toInt(), 0xff195245.toInt())).apply {
            cornerRadii = radii
            setStroke(app.dp(3), Look.CREAM)
        }
        val glow = GradientDrawable().apply {
            gradientType = GradientDrawable.RADIAL_GRADIENT
            colors = intArrayOf(0x70ffc65c, 0x24f2a33a, 0x00f2a33a)
            gradientRadius = across * 0.45f
            setGradientCenter(0.5f, 0.5f)
            cornerRadii = radii
        }
        return FrameLayout(app).apply {
            addView(LinearLayout(app).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER_HORIZONTAL
                background = LayerDrawable(arrayOf(wall, glow))
                setPadding(app.dp(18), app.dp(68), app.dp(18), app.dp(18))
                addView(ImageView(app).apply { setImageResource(R.drawable.flame); importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO }, LinearLayout.LayoutParams(app.dp(36), app.dp(52)))
                addView(ask, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(60) })
            }, LayoutParams(across, WRAP_CONTENT, Gravity.CENTER_HORIZONTAL))
            asks = ask
        }
    }

    fun dress(prefs: JSONObject, night: Boolean, secret: Boolean) {
        backdrop.dress(prefs, night, secret && prefs.optString("private_look", "dark") != "own", app.home)
        heading.visibility = if (secret) VISIBLE else GONE
        hint.visibility = heading.visibility
        heading.text = Core.word("Private tabs")
        hint.text = Core.fill("Private tabs are never saved. They close when you close {app}.")
        heading.setTextColor(if (backdrop.dark) 0xffededed.toInt() else Look.ink)
        hint.setTextColor(if (backdrop.dark) 0xffa6a6a6.toInt() else Look.quiet)
        fill()
    }

    fun fill() {
        val sites = Core.ask("tiles").optJSONArray("tiles")?.let { all -> (0 until all.length()).map { all.getJSONObject(it) } } ?: listOf()
        names = sites.joinToString(",") { it.optString("title") }
        tiles.removeAllViews()
        val width = app.resources.displayMetrics.widthPixels - app.dp(32)
        // As many as fit: four, as drawn, down to one at the largest text.
        val n = if (Look.door) 1 else (width / app.dp(72 * minOf(2f, app.resources.configuration.fontScale).coerceAtLeast(1f))).coerceIn(1, 4)
        tiles.columnCount = n
        val each = width / n
        val all = sites.map { it.optString("url") to it.optString("title") } + if (sites.size < 12) listOf(null) else listOf()
        all.forEachIndexed { i, site ->
            tiles.addView(if (Look.door) line(site) else tile(site), GridLayout.LayoutParams().apply { this.width = each; if (i >= n && !Look.door) topMargin = app.dp(24) })
        }
    }

    private fun tile(site: Pair<String, String>?): View = with(Look) {
        val box = FrameLayout(app).apply {
            background = round(app, if (dark) 0xff2d2d2d.toInt() else -1, 16)
            elevation = app.dp(1).toFloat()
            if (site == null) addView(icon(app, R.drawable.plus), LayoutParams(app.dp(24), app.dp(24), Gravity.CENTER))
            else addView(chip(app, Core.ask("letter", "title" to site.second, "url" to site.first).optString("text"), site.first),
                LayoutParams(app.dp(24), app.dp(24), Gravity.CENTER))
        }
        val name = site?.let { it.second.ifEmpty { it.first } } ?: Core.word("Add a site")
        LinearLayout(app).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            addView(box, LinearLayout.LayoutParams(app.dp(56), app.dp(56)))
            addView(text(app, name, 13f, if (backdrop.dark) 0xffededed.toInt() else ink, lines = 1).apply { gravity = Gravity.CENTER },
                LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = app.dp(8) })
            contentDescription = name
            isClickable = true
            setOnClickListener { if (site == null) app.askForSite() else app.load(site.first) }
            if (site != null) setOnLongClickListener { more(box, site.first) }
        }
    }

    private fun more(at: View, url: String): Boolean {
        PopupMenu(app, at).apply {
            menu.add(Core.word("Remove from Home")).setOnMenuItemClickListener { Core.ask("remove tile", "url" to url); fill(); true }
        }.show()
        return true
    }

    /** A site as a line of Jñānadvāra's list. */
    private fun line(site: Pair<String, String>?): View = with(Look) {
        val name = site?.let { it.second.ifEmpty { it.first } } ?: Core.word("Add a site")
        val words = if (backdrop.dark) 0xffededed.toInt() else 0xff10312a.toInt()   // on the background, by day and by night
        LinearLayout(app).apply {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = app.dp(52)
            setPadding(app.dp(4), app.dp(4), app.dp(4), app.dp(4))
            background = pressable(app, 0, 12)
            addView(if (site == null) icon(app, R.drawable.plus, words, 26)
                else chip(app, Core.ask("letter", "title" to site.second, "url" to site.first).optString("text"), site.first, 26))
            addView(text(app, name, 16f, words, lines = 1), LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f).apply { marginStart = app.dp(12) })
            contentDescription = name
            setOnClickListener { if (site == null) app.askForSite() else app.load(site.first) }
            if (site != null) setOnLongClickListener { more(this, site.first) }
        }
    }
}


package antarjala.phone

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Intent
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import org.wpewebkit.wpeview.WPEDownload

/**
 * Files kept from pages, in the app's own process, as the iPhone keeps them (ios/Downloads.swift): no service, no
 * system download manager. Each has an entry in the core; a private tab's never records where it came from.
 */
class Downloads(private val app: MainActivity) {
    val folder: File = app.filesDir.resolve("Downloads").apply { mkdirs() }
    private val going = HashMap<String, Pair<WPEDownload, Float>>()
    var onChange: () -> Unit = {}

    /** How far one on its way has got, nought to one. */
    fun part(name: String): Float? = going[name]?.second

    fun start(download: WPEDownload, secret: Boolean) {
        val name = free(download.suggestedFileName.ifEmpty { download.url.lastPathSegment ?: "download" })
        val url = if (secret) "" else download.url.toString()
        Core.ask("download", "path" to name, "url" to url, "done" to false)
        going[name] = download to 0f
        onChange()
        download.start(File(folder, name), object : WPEDownload.Listener {
            override fun onProgress(dl: WPEDownload, got: Long, all: Long) = app.runOnUiThread {
                if (name in going) going[name] = dl to if (all > 0) got.toFloat() / all else 0f
                onChange()
            }
            override fun onFinished(dl: WPEDownload) = app.runOnUiThread {
                going.remove(name)
                Core.ask("download", "path" to name, "url" to url, "done" to true)
                app.note(Core.fill("Done: {name}", "name" to name))
                onChange()
            }
            override fun onFailed(dl: WPEDownload, code: Int, why: String) = app.runOnUiThread {
                going.remove(name)
                onChange()
            }
        })
    }

    /** A name not yet in the folder: "a.pdf", then "a 2.pdf". */
    private fun free(wanted: String): String {
        val clean = wanted.substringAfterLast('/').replace(Regex("[\\\\:*?\"<>|\\u0000-\\u001f]"), "_").ifEmpty { "download" }
        val (stem, dot) = clean.lastIndexOf('.').let { if (it > 0) clean.substring(0, it) to clean.substring(it) else clean to "" }
        var name = clean
        var n = 2
        while (File(folder, name).exists() || name in going) name = "$stem ${n++}$dot"
        return name
    }

    /** Taken from the list, its file with it. */
    fun remove(name: String) {
        going.remove(name)?.first?.cancel()
        File(folder, name).delete()
        Core.ask("download", "path" to name)
        onChange()
    }

    /** Taken from the list while keeping the file on disk. */
    fun removeRecordOnly(name: String) {
        going.remove(name)?.first?.cancel()
        Core.ask("download", "path" to name)
        onChange()
    }

    /** Removes all finished download entries from the list while keeping their files on disk. */
    fun clearFinished() {
        val all = Core.ask("downloads").optJSONArray("files") ?: return
        for (i in 0 until all.length()) {
            val one = all.getJSONObject(i)
            val name = one.optString("path")
            if (name.isNotEmpty() && one.optBoolean("done")) {
                Core.ask("download", "path" to name)
            }
        }
        onChange()
    }

    fun open(name: String) {
        val uri = Uri.parse("content://${app.packageName}.files/" + Uri.encode(name))
        val view = Intent(Intent.ACTION_VIEW).setDataAndType(uri, Files.type(name)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        runCatching { app.startActivity(Intent.createChooser(view, name)) }
    }
}

/** Lends a kept file to the app it is opened in, for as long as that app was given it. */
class Files : ContentProvider() {
    private fun file(uri: Uri) = File(context!!.filesDir.resolve("Downloads"), uri.lastPathSegment ?: "").takeIf { it.parentFile?.name == "Downloads" && it.isFile }

    override fun onCreate() = true
    override fun getType(uri: Uri) = type(uri.lastPathSegment ?: "")
    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor? =
        file(uri)?.let { ParcelFileDescriptor.open(it, ParcelFileDescriptor.MODE_READ_ONLY) }

    override fun query(uri: Uri, columns: Array<out String>?, a: String?, b: Array<out String>?, c: String?): Cursor? {
        val f = file(uri) ?: return null
        return MatrixCursor(arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).apply { addRow(arrayOf<Any>(f.name, f.length())) }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, a: String?, b: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, a: String?, b: Array<out String>?) = 0

    companion object {
        fun type(name: String) = MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"
    }
}

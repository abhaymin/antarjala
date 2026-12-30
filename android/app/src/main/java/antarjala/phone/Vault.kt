package antarjala.phone

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.View
import antarjala.phone.Look.dp
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONArray
import org.json.JSONObject

/**
 * Unified Self Password Manager & Direct Zero-Plugin Bitwarden/Vaultwarden controller for Android.
 * All crypto, encryption, TLS, and sync live in `antarjala-core` (`libantarjala_core.so`).
 * Device key wrapping uses the Android Keystore (AES-256-GCM) with zero extra dependencies.
 */
class Vault(private val app: MainActivity) {
    companion object {
        /** The sign-in script's own world: a page can neither post as it nor reach what it is given (src/native.rs). */
        const val WORLD = "search-forms"
    }

    private val main = Handler(Looper.getMainLooper())
    private var pending: Triple<Tab, String, Pair<String, String>>? = null // tab, url, (user, pass)
    private val lastUserByTab = HashMap<Tab, Pair<String, String>>() // tab -> (host, user)
    private var clearClipRunnable: Runnable? = null
    val breaches = HashMap<String, Int>()
    private var searchQuery = ""
    private var filter = "all"

    private fun prefsStore() = app.getSharedPreferences("antarjala_vault", Context.MODE_PRIVATE)

    private fun keystoreKey(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val alias = "antarjala_vault_dk_wrap"
        (ks.getKey(alias, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return gen.generateKey()
    }

    /** Something kept on the phone, closed with a key that never leaves the Android Keystore. */
    private fun kept(name: String): String? = runCatching {
        val iv = prefsStore().getString("${name}_iv", null) ?: return null
        val ct = prefsStore().getString("${name}_ct", null) ?: return null
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, keystoreKey(), GCMParameterSpec(128, Base64.decode(iv, Base64.NO_WRAP)))
        val raw = cipher.doFinal(Base64.decode(ct, Base64.NO_WRAP))
        if (raw.size == 64) Base64.encodeToString(raw, Base64.NO_WRAP) else null
    }.getOrNull()

    /** Whether it is there now, read back: a key that wasn't kept must not be the only way in. */
    private fun keep(name: String, b64: String): Boolean {
        runCatching {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, keystoreKey())
            val ct = cipher.doFinal(Base64.decode(b64, Base64.NO_WRAP))
            prefsStore().edit()
                .putString("${name}_iv", Base64.encodeToString(cipher.iv, Base64.NO_WRAP))
                .putString("${name}_ct", Base64.encodeToString(ct, Base64.NO_WRAP))
                .commit()
        }
        return kept(name) == b64
    }

    /** Retrieves or creates a 64-byte random device key. */
    fun loadOrCreateDeviceKey(): String? {
        kept("dk")?.let { return it }
        // Passwords are here already: a new key could not open them, and must not take the old one's place.
        if (Core.ask("vault_status").optBoolean("has_file")) return null
        return runCatching {
            val raw = ByteArray(64).also { SecureRandom().nextBytes(it) }
            Base64.encodeToString(raw, Base64.NO_WRAP).takeIf(::storeDeviceKey)
        }.getOrNull()
    }

    fun storeDeviceKey(b64: String) = keep("dk", b64)

    /** Changes the master password, or with nothing in `next` takes it away: then the kept key alone opens the vault, so it goes first. */
    fun setMaster(current: String, next: String): JSONObject {
        if (next.isEmpty()) {
            val open = Core.ask("vault_unlock", "password" to current)
            if (!open.optBoolean("ok")) return open
            if (!storeDeviceKey(Core.ask("vault_device_key").optString("device_key")))
                return JSONObject().put("error", Core.word("The keyring didn't keep the key, so your master password stays"))
        }
        return Core.ask("vault_set_master", "current" to current, "next" to next)
    }

    /** Bitwarden's key, there only where passkeys work without the master password. */
    fun passkeyKey(): String? = kept("bk")

    /** Keeps the open vault's key where passkeys work without the master password, and takes it away where they don't. */
    fun keepPasskeyKey() {
        val wanted = !app.prefs.optBoolean("passkey_password", true) && app.prefs.optString("passwords") == "bitwarden"
        if (wanted && Core.ask("vault_status").optBoolean("bw_connected")) {
            val said = Core.ask("bw_key")
            if (!said.isNull("key")) keep("bk", said.getString("key"))
        } else prefsStore().edit().remove("bk_iv").remove("bk_ct").apply()
    }

    /** Bitwarden was opened, or signed in to. */
    fun opened() { if (!app.prefs.optBoolean("passkey_password", true)) keepPasskeyKey() }

    /** A script for the page at `url`, which does nothing in any other: the engine can be a moment ahead of the page. */
    fun tell(tab: Tab, url: String, js: String) {
        tab.view?.evaluateJavascript(Core.ask("only_at", "url" to url, "js" to js).getString("text")) {}
    }

    /** Ensures the self-vault is unlocked when no separate master password is set. */
    fun ensureSelfOpen(): Boolean {
        val st = Core.ask("vault_status")
        if (st.optBoolean("unlocked")) return true
        if (st.optBoolean("has_master")) return false
        val dk = loadOrCreateDeviceKey() ?: return false
        return Core.ask("vault_unlock", "device_key" to dk).optBoolean("ok")
    }

    /** The same in the sign-in script's own world, where what is filled is out of the page's reach on its way. */
    private fun fill(tab: Tab, url: String, js: String) {
        tab.content?.run(Core.ask("only_at", "url" to url, "js" to js).getString("text"), WORLD)
    }

    /** Handles messages posted by `shared/forms.js` (`searchForms`). */
    fun onFormMessage(tab: Tab, raw: String) {
        val keeper = app.prefs.optString("passwords", "browser")
        if (keeper != "browser" && keeper != "bitwarden") return
        val m = runCatching { JSONObject(raw) }.getOrNull() ?: return
        val url = tab.loaded   // not the address of a page still on its way
        if (!url.startsWith("https://") && !url.startsWith("http://")) return
        val mode = if (m.optString("mode") == "totp") "totp" else "pass"
        val auto = m.optBoolean("auto", false)
        val curHost = Core.ask("host", "url" to url).optString("text")
        val prefer = lastUserByTab[tab]?.let { (lh, lu) ->
            if (lh.isNotEmpty() && curHost.isNotEmpty() && (lh == curHost || curHost.endsWith(".$lh") || lh.endsWith(".$curHost"))) lu else ""
        } ?: ""
        when (m.optString("kind")) {
            // The first step of a sign-in: who, with the password on the next page.
            "named" -> if (curHost.isNotEmpty()) lastUserByTab[tab] = curHost to m.optString("user")
            "sent" -> if (!tab.secret) {
                val user = m.optString("user").ifEmpty { prefer }
                if (user.isNotEmpty() && curHost.isNotEmpty()) lastUserByTab[tab] = curHost to user
                pending = Triple(tab, url, user to m.optString("pass"))
            }
            "focus" -> {
                if (keeper == "browser") ensureSelfOpen()
                val res = Core.ask("vault_list", "url" to url)
                if (res.optBoolean("locked")) {
                    if (mode != "totp" || !auto || prefer.isNotEmpty()) {
                        val label = if (keeper == "bitwarden") "Bitwarden" else "Vault"
                        showAccounts(tab, url, emptyList(), label, mode, prefer)
                    }
                    return
                }
                val arr = res.optJSONArray("items") ?: JSONArray()
                val users = (0 until arr.length())
                    .map { arr.getJSONObject(it) }
                    .filter { mode != "totp" || it.optBoolean("has_totp", false) }
                    .map { JSONObject().put("user", it.optString("user")).put("id", it.optString("id")).put("host", it.optString("on")) }
                showAccounts(tab, url, users, null, mode, prefer)
            }
            "fill" -> {
                val user = m.optString("user")
                if (user.isNotEmpty() && curHost.isNotEmpty()) lastUserByTab[tab] = curHost to user
                val res = Core.ask("vault_list", "url" to url)
                val arr = res.optJSONArray("items") ?: return
                val id = picked(arr, m, false) ?: return
                val sec = Core.ask("vault_get", "id" to id, "url" to url)
                val pass = sec.optString("pass")
                if (sec.has("pass")) fill(tab, url, "window.__searchFill && window.__searchFill(${JSONObject.quote(user)}, ${JSONObject.quote(pass)})")
            }
            "fill_totp" -> {
                val user = m.optString("user")
                val res = Core.ask("vault_list", "url" to url)
                val arr = res.optJSONArray("items") ?: return
                val id = picked(arr, m, true) ?: return
                val sec = Core.ask("vault_get", "id" to id, "url" to url)
                val code = sec.optString("totp")
                if (code.isNotEmpty() && code != "null") {
                    fill(tab, url, "window.__searchFillTotp && window.__searchFillTotp(${JSONObject.quote(code)})")
                }
            }
            "vtype", "vtype_totp" -> {
                val totp = m.optString("kind") == "vtype_totp"
                val user = m.optString("user")
                if (user.isNotEmpty() && curHost.isNotEmpty()) lastUserByTab[tab] = curHost to user
                val arr = Core.ask("vault_list", "url" to url).optJSONArray("items") ?: return
                val id = picked(arr, m, totp) ?: return
                val sec = Core.ask("vault_get", "id" to id, "url" to url)
                val name = if (totp) "totp" else "pass"
                if (!sec.isNull(name)) type(tab, url, sec.optString(name), user, name)
            }
            "vtype_clip" -> {
                val cm = app.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                val text = cm.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(app)?.toString() ?: ""
                if (text.isEmpty()) app.note(Core.word("Clipboard is empty")) else type(tab, url, text, "", "clipboard")
            }
            "vtype_ready" -> {
                val t = typing?.takeIf { it.tab === tab && it.url == url && it.token == m.optString("token") } ?: return
                typing = null
                if (!m.optBoolean("ok")) return app.note(Core.word("Click a password or text field first"))
                fill(tab, url, "window.__searchVTypeChar && Array.from(${JSONObject.quote(t.text)}).forEach(function (c) { window.__searchVTypeChar(c); })")
            }
            "unlock" -> {
                Settings(app).open()
            }
        }
    }

    /** The login a row stands for; by its name where the row said no more. */
    private fun picked(items: JSONArray, m: JSONObject, totp: Boolean): String? {
        val (id, user) = m.optString("id") to m.optString("user")
        return (0 until items.length()).map { items.getJSONObject(it) }.firstOrNull {
            if (id.isNotEmpty()) it.optString("id") == id
            else (it.optString("user") == user || totp && user.isEmpty()) && (!totp || it.optBoolean("has_totp", false))
        }?.optString("id")
    }

    /** Whether this name and password are kept already for another address of the site, with none for this one. */
    private fun knownElsewhere(url: String, user: String, pass: String): Boolean {
        val items = Core.ask("vault_list", "url" to url).optJSONArray("items") ?: return false
        val same = (0 until items.length()).map { items.getJSONObject(it) }.filter { it.optString("user") == user }
        return same.none { it.optString("on").isEmpty() } && same.any { Core.ask("vault_get", "id" to it.optString("id")).optString("pass") == pass }
    }

    /** What waits to be typed until the page says its field is ready. */
    private class Typing(val tab: Tab, val url: String, val token: String, val text: String)
    private var typing: Typing? = null

    /** Types into the field letter by letter, as the desktop's virtual keyboard does (src/vault.rs). */
    private fun type(tab: Tab, url: String, text: String, user: String, mode: String) {
        val host = Core.ask("host", "url" to url).optString("text")
        if (!url.startsWith("https://") && app.prefs.optBoolean("vault_require_https", true) && host !in setOf("localhost", "127.0.0.1", "[::1]"))
            return app.note(Core.word("Virtual typing is blocked on insecure http pages"))
        val t = Typing(tab, url, java.util.UUID.randomUUID().toString(), text)
        typing = t
        main.postDelayed({ if (typing === t) typing = null }, 3000)
        fill(tab, url, "window.__searchPrepareVType && window.__searchPrepareVType(${JSONObject.quote(t.token)}, ${JSONObject.quote(user)}, ${JSONObject.quote(mode)})")
    }

    private fun showAccounts(tab: Tab, url: String, users: List<JSONObject>, locked: String?, mode: String, prefer: String) {
        val uJson = JSONArray(users).toString()
        val lJson = if (locked == null) "null" else JSONObject.quote(locked)
        val mJson = JSONObject.quote(mode)
        val pJson = JSONObject.quote(prefer)
        fill(tab, url, "window.__searchAccounts && window.__searchAccounts($uJson, $lJson, $mJson, $pJson, ${Core.ask("menu_words")})")
    }

    /** Called when a page moves on after a sign-in form was submitted: auto-save with Undo or ask. */
    fun movedOn(tab: Tab) {
        val p = pending ?: return
        if (p.first !== tab) return
        pending = null
        val (_, url, creds) = p
        val (user, pass) = creds
        val keeper = app.prefs.optString("passwords", "browser")
        if (keeper != "browser" && keeper != "bitwarden") return
        val host = Core.ask("host", "url" to url).optString("text")
        if (host.isEmpty()) return
        val saving = app.prefs.optString("password_saving", "save")
        val who = user.ifEmpty { Core.word("this sign-in") }
        if (keeper == "browser" && !ensureSelfOpen()) return
        if (knownElsewhere(url, user, pass)) return
        if (saving == "ask") {
            app.lay(Ask(app, Core.fill("Save the password for {who} on {site}?", "who" to who, "site" to host), Core.word("Save"), false) {
                Thread {
                    val r = Core.ask("vault_save", "url" to url, "name" to host, "user" to user, "pass" to pass)
                    main.post {
                        if (r.optBoolean("ok")) app.note(Core.word("Saved to your vault"))
                        else app.note(r.optString("error", "Could not save"))
                    }
                }.start()
            })
            return
        }
        Thread {
            val r = Core.ask("vault_save", "url" to url, "name" to host, "user" to user, "pass" to pass)
            if (!r.optBoolean("ok")) return@Thread
            val savedId = r.optString("id")
            val prev = r.optJSONObject("previous")
            main.post {
                val msg = Core.fill("Saved the password for {who} on {site}", "who" to who, "site" to host)
                app.note(msg)
                app.lay(Ask(app, msg, Core.word("Undo"), true) {
                    Thread {
                        if (prev != null) {
                            Core.ask(
                                "vault_save",
                                "id" to prev.optString("id"),
                                "url" to prev.optString("url", url),
                                "name" to prev.optString("name"),
                                "user" to prev.optString("user"),
                                "pass" to prev.optString("pass"),
                                "totp" to prev.optString("totp"),
                                "notes" to prev.optString("notes"),
                            )
                        } else {
                            Core.ask("vault_delete", "id" to savedId)
                        }
                        main.post {
                            app.note(Core.fill(if (prev != null) "Put back the old password for {who} on {site}" else "Removed the password for {who} on {site}", "who" to who, "site" to host))
                        }
                    }.start()
                })
            }
        }.start()
    }

    /** Copies a secret to the clipboard and clears it after `vault_clipboard_seconds`. */
    fun copySecret(secret: String, noteText: String? = null) {
        val cm = app.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText("password", secret).apply {
            description.extras = android.os.PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }   // not shown in Android's own preview
        })
        val secs = app.prefs.optInt("vault_clipboard_seconds", 30).coerceIn(15, 60)
        app.note(noteText ?: Core.fill("Copied. The clipboard forgets it in {n} seconds.", "n" to secs.toString()))
        clearClipRunnable?.let { main.removeCallbacks(it) }
        val r = Runnable {
            val cur = cm.primaryClip?.getItemAt(0)?.text?.toString()
            if (cur == secret) cm.setPrimaryClip(ClipData.newPlainText("", ""))
        }
        clearClipRunnable = r
        main.postDelayed(r, secs * 1000L)
    }

    /** Full Vault Manager page (Self-Vault or synced Bitwarden/Vaultwarden items) with search, filters, Add/Edit/Reveal, and HIBP breach check. */
    fun listPage(): Page = Page(app, { Core.word("Passwords") }) { page ->
        val keeper = app.prefs.optString("passwords", "browser")
        if (keeper == "browser") ensureSelfOpen()
        val res = Core.ask("vault_search", "text" to searchQuery)
        val locked = res.optBoolean("locked")
        val items = res.optJSONArray("items") ?: JSONArray()
        val st = Core.ask("vault_status")
        val hr = st.optJSONObject("health")
        val total = hr?.optInt("total") ?: items.length()
        val weakCount = hr?.optInt("weak") ?: 0
        val reusedCount = hr?.optInt("reused") ?: 0
        val breachedCount = breaches.values.count { it > 0 }
        val healthText = buildList {
            add(Core.fill("{n} saved logins", "n" to total.toString()))
            if (weakCount > 0) add(Core.fill("{n} weak", "n" to weakCount.toString()))
            if (reusedCount > 0) add(Core.fill("{n} reused", "n" to reusedCount.toString()))
            if (breachedCount > 0) add("Breached ($breachedCount)")
        }.joinToString(" · ")

        val actionRows = ArrayList<View>()
        var add: View? = null
        if (!locked) {
            actionRows += Page.block(app, Core.word("Passwords"), healthText)
            actionRows += Row(app, R.drawable.plus, Core.word("Add login")) {
                val gen = Core.ask("vault_generate", "length" to 20).optString("password")
                app.lay(Ask(app, Core.word("Add login"), Core.word("Save"), false, null, listOf(
                    "Site URL (https://...)" to "",
                    "Name" to "",
                    "Username" to "",
                    "Password" to gen,
                    "TOTP secret (optional)" to "",
                    "Notes" to "",
                )) { said ->
                    val url = said.getOrNull(0).orEmpty()
                    val name = said.getOrNull(1).orEmpty().ifEmpty { Core.ask("host", "url" to url).optString("text") }
                    Thread {
                        val r = Core.ask(
                            "vault_save",
                            "url" to url,
                            "name" to name,
                            "user" to said.getOrNull(2).orEmpty(),
                            "pass" to said.getOrNull(3).orEmpty(),
                            "totp" to said.getOrNull(4).orEmpty(),
                            "notes" to said.getOrNull(5).orEmpty(),
                        )
                        main.post {
                            if (r.optBoolean("ok")) {
                                page.say(Core.word("Saved to your vault"))
                                page.refresh()
                            } else page.say(r.optString("error", "Could not save"))
                        }
                    }.start()
                })
            }
            if (Look.door) add = actionRows.removeAt(actionRows.size - 1)   // it heads the list
            actionRows += Row(app, R.drawable.shield, Core.word("Check breaches (HIBP)"), Core.word("Uses k-anonymity (only a 5-char SHA-1 prefix is sent)")) {
                page.say(Core.word("Thinking…"))
                Thread {
                    val r = Core.ask("vault_hibp_check")
                    main.post {
                        if (r.has("error")) {
                            page.say(r.optString("error"))
                        } else {
                            breaches.clear()
                            val obj = r.optJSONObject("results")
                            if (obj != null) {
                                val keys = obj.keys()
                                while (keys.hasNext()) {
                                    val k = keys.next()
                                    breaches[k] = obj.optInt(k, 0)
                                }
                            }
                            val checked = r.optInt("checked")
                            val found = r.optInt("breached")
                            page.say(if (found > 0) "Checked $checked logins: $found breached" else "Checked $checked logins: no breaches found")
                            page.refresh()
                        }
                    }
                }.start()
            }
        }
        actionRows += Row(app, R.drawable.key, Core.word("Generate")) {
            val pw = Core.ask("vault_generate", "length" to 20).optString("password")
            copySecret(pw)
        }
        actionRows += Row(app, R.drawable.plus, Core.word("Passphrase")) {
            copySecret(Core.ask("vault_generate", "words" to 6).optString("password"))
        }
        if (!locked && keeper == "bitwarden") {
            actionRows += Row(app, R.drawable.retry, Core.word("Sync")) {
                Thread {
                    val r = Core.ask("bw_sync")
                    main.post {
                        if (r.optBoolean("ok")) page.say(Core.fill("Synced {n} logins from Bitwarden", "n" to r.optInt("count").toString()))
                        else page.say("Bitwarden: ${r.optString("error")}")
                        page.refresh()
                    }
                }.start()
            }
        }
        actionRows += Row(app, R.drawable.lock, Core.word("Lock")) {
            breaches.clear()
            Core.ask("vault_lock")
            page.say(Core.word("Vault locked"))
            page.refresh()
        }
        val top = card(app, actionRows)

        if (locked) {
            return@Page listOf(top, card(app, listOf(
                Row(app, R.drawable.lock, Core.word("Vault is locked"), Core.word("Unlock in Settings › Passwords")) {
                    app.lay(Ask(app, Core.word("Unlock vault"), Core.word("Unlock"), false, null, listOf(Core.word("Master password") to "")) { said ->
                        Thread {
                            val r = Core.ask("vault_unlock", "keeper" to keeper, "password" to said[0])
                            main.post {
                                if (r.optBoolean("ok")) { if (keeper == "bitwarden") opened(); page.refresh() } else page.say(r.optString("error", "Failed"))
                            }
                        }.start()
                    })
                }
            )))
        }

        // Search & Filter card
        val searchBox = android.widget.EditText(app).apply {
            hint = Core.word("Search passwords")
            setText(searchQuery)
            setSingleLine()
            textSize = 15f
            setTextColor(Look.ink)
            setHintTextColor(Look.quiet)
            background = Look.round(app, Look.wash, 12)
            setPadding(app.dp(12), app.dp(8), app.dp(12), app.dp(8))
            minHeight = app.dp(44)
            imeOptions = android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH
            setOnEditorActionListener { _, actionId, _ ->
                if (actionId == android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH) {
                    searchQuery = text.toString().trim()
                    page.refresh()
                    true
                } else false
            }
        }
        val searchRow = android.widget.LinearLayout(app).apply {
            gravity = android.view.Gravity.CENTER_VERTICAL
            setPadding(app.dp(16), app.dp(12), app.dp(16), app.dp(8))
            addView(searchBox, android.widget.LinearLayout.LayoutParams(0, android.view.ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            addView(Look.text(app, Core.word("Search"), 14f, Look.ink, 600).apply {
                gravity = android.view.Gravity.CENTER
                minHeight = app.dp(44)
                setPadding(app.dp(12), 0, app.dp(12), 0)
                background = Look.pressable(app, Look.wash, 12)
                setOnClickListener {
                    searchQuery = searchBox.text.toString().trim()
                    page.refresh()
                }
            }, android.widget.LinearLayout.LayoutParams(android.view.ViewGroup.LayoutParams.WRAP_CONTENT, app.dp(44)).apply { marginStart = app.dp(8) })
        }
        val filterScroll = android.widget.HorizontalScrollView(app).apply {
            isHorizontalScrollBarEnabled = false
            setPadding(app.dp(16), app.dp(4), app.dp(16), app.dp(12))
            val row = android.widget.LinearLayout(app)
            listOf(
                "all" to Core.word("All"),
                "weak" to Core.word("Weak"),
                "reused" to Core.word("Reused"),
                "totp" to "2FA",
                "passkey" to Core.word("Passkey"),
                "breached" to Core.word("Breached"),
            ).forEachIndexed { idx, (fid, label) ->
                val selected = filter == fid
                row.addView(Look.text(app, label, 13f, if (selected) Look.ground else Look.ink, if (selected) 600 else 400).apply {
                    gravity = android.view.Gravity.CENTER
                    minHeight = app.dp(44)
                    setPadding(app.dp(14), 0, app.dp(14), 0)
                    background = Look.round(app, if (selected) Look.ink else Look.wash, 14)
                    setOnClickListener {
                        filter = fid
                        page.refresh()
                    }
                }, android.widget.LinearLayout.LayoutParams(android.view.ViewGroup.LayoutParams.WRAP_CONTENT, app.dp(44)).apply {
                    if (idx > 0) marginStart = app.dp(8)
                })
            }
            addView(row)
        }
        val searchCard = card(app, listOf(searchRow, filterScroll))

        val rows = ArrayList<View>()
        for (i in 0 until items.length()) {
            val one = items.getJSONObject(i)
            val id = one.optString("id")
            val host = one.optString("host").removePrefix("www.")
            val url = one.optString("url")
            val title = host.ifEmpty { one.optString("name") }
            val user = one.optString("user")
            val hasTotp = one.optBoolean("has_totp")
            val hasPasskey = one.optBoolean("has_passkey")
            val isWeak = one.optBoolean("is_weak")
            val isReused = one.optBoolean("is_reused")
            val breachCount = breaches[id] ?: 0
            val keep = when (filter) {
                "weak" -> isWeak
                "reused" -> isReused
                "totp" -> hasTotp
                "passkey" -> hasPasskey
                "breached" -> breachCount > 0
                else -> true
            }
            if (!keep) continue
            val badges = buildList {
                if (user.isNotEmpty()) add(user)
                if (hasTotp) add("2FA")
                if (hasPasskey) add(Core.word("Passkey"))
                if (isWeak) add(Core.word("Weak"))
                if (isReused) add(Core.word("Reused"))
                if (breachCount > 0) add("Breached ($breachCount)")
            }.joinToString(" · ")
            rows += Row(app, if (breachCount > 0) R.drawable.shield else if (hasPasskey) R.drawable.passkey else R.drawable.key, title, badges.ifEmpty { null }, Row.End.Chevron) {
                if (!Look.door) return@Row app.lay(detailPage(id, title, url, user, hasTotp, page))
                val card = detailPage(id, title, url, user, hasTotp, page)
                card.gone = { if (chosen == id) chosen = null; page.refresh() }
                app.card(card)   // the one before goes first
                chosen = id
                page.refresh()
            }.apply {
                if (id != chosen) return@apply
                background = Look.pressable(app, Look.wash, 12)
                isSelected = true
                // Into sight, above its card.
                post { requestRectangleOnScreen(android.graphics.Rect(0, 0, width, height), Look.moving(1) == 0L) }
            }
        }
        if (rows.isEmpty()) {
            rows += Page.block(app, Core.word("No saved passwords yet"), Core.word("Sign in to a site or add logins in your vault"))
        }
        if (!Look.door) return@Page listOf(top, searchCard, card(app, rows))
        // The list first, and what is done with all of it below.
        listOf(searchCard, card(app, listOfNotNull(add) + rows), top)
    }

    private var chosen: String? = null   // whose card is open, in Jñānadvāra's list

    /** A line of the card: what it is, what it says, and buttons at its end. */
    private fun line(name: String, said: String?, body: View? = null, vararg acts: Triple<Int, String, () -> Unit>): View = android.widget.LinearLayout(app).apply {
        gravity = android.view.Gravity.CENTER_VERTICAL
        minimumHeight = app.dp(56)
        setPadding(app.dp(16), app.dp(6), app.dp(4), app.dp(6))
        addView(android.widget.LinearLayout(app).apply {
            orientation = android.widget.LinearLayout.VERTICAL
            addView(Look.text(app, name, 13f, Look.quiet))
            if (said != null) addView(Look.text(app, said, 16f).apply { textDirection = View.TEXT_DIRECTION_FIRST_STRONG_LTR; textAlignment = View.TEXT_ALIGNMENT_VIEW_START })
            if (body != null) addView(body)
        }, android.widget.LinearLayout.LayoutParams(0, android.view.ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        for ((icon, word, act) in acts) addView(android.widget.ImageButton(app).apply {
            setImageResource(icon)
            imageTintList = android.content.res.ColorStateList.valueOf(Look.ink)
            background = Look.pressable(app, 0, 24)
            contentDescription = word
            setOnClickListener { act() }
        }, android.widget.LinearLayout.LayoutParams(app.dp(48), app.dp(48)))
    }

    /** The two-factor code and the time it has left. Asking for it keeps the vault from locking itself, so it stops after two minutes. */
    private fun codeLeft(id: String): View = object : android.widget.TextView(app) {
        private var ticks = 120
        private val tick = object : Runnable {
            override fun run() {
                val live = Core.ask("vault_get", "id" to id)
                val code = live.optString("totp")
                if (ticks-- == 0 || live.isNull("totp") || code.isEmpty()) { text = "•••••• "; return }
                val left = live.optInt("totp_ttl")
                val time = Core.fill("{n} s", "n" to left.toString())
                text = android.text.SpannableString("${code.take(code.length / 2)} ${code.drop(code.length / 2)}   $time").apply {
                    setSpan(android.text.style.ForegroundColorSpan(if (left <= 5) Look.alarm else Look.quiet), length - time.length, length, 0)
                }
                postDelayed(this, 1000)
            }
        }
        init {
            textSize = 20f
            setTextColor(Look.ink)
            fontFeatureSettings = "tnum"   // the numbers keep their places
        }
        override fun onAttachedToWindow() { super.onAttachedToWindow(); tick.run() }
        override fun onDetachedFromWindow() { removeCallbacks(tick); super.onDetachedFromWindow() }
    }

    private fun detailPage(id: String, title: String, initialUrl: String, initialUser: String, hasTotp: Boolean, parent: Page): Page {
        var revealed = false
        return Page(app, { title }, Look.door) { detail ->
            val sec = Core.ask("vault_entry", "id" to id)
            val url = sec.optString("url", initialUrl)
            val name = sec.optString("name", title).ifEmpty { title }
            val user = sec.optString("user", initialUser)
            val pass = sec.optString("pass")
            val totp = sec.optString("totp")
            val notes = sec.optString("notes")
            val breachCount = breaches[id]
            val shownPass = if (revealed) pass else "•".repeat(pass.length.coerceIn(8, 16))
            val reveal = { revealed = !revealed; detail.refresh() }
            val copyUser = {
                val cm = app.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("username", user))
                detail.say(Core.word("Copied"))
            }
            val copyPass = { if (pass.isNotEmpty()) copySecret(pass) }
            val copyCode = {
                val live = Core.ask("vault_get", "id" to id)
                val code = live.optString("totp")
                if (code.isNotEmpty() && code != "null")
                    copySecret(code, Core.fill("Copied. This code works for {n} more seconds.", "n" to live.optInt("totp_ttl").toString()))
            }
            val info = ArrayList<View>()
            if (Look.door) {
                // Each line with what is done with it at its end.
                val hide = Core.word(if (revealed) "Hide password" else "Reveal password")
                if (url.isNotEmpty()) info += line(Core.word("Site"), url)
                if (user.isNotEmpty()) info += line(Core.word("Username"), user, null, Triple(R.drawable.copy, Core.word("Copy Username"), copyUser))
                info += line(Core.word("Password"), shownPass, null, Triple(R.drawable.eye, hide, reveal), Triple(R.drawable.copy, Core.word("Copy Password"), copyPass))
                if (hasTotp) info += line("2FA", null, codeLeft(id), Triple(R.drawable.copy, Core.word("Copy TOTP"), copyCode))
            } else {
            if (url.isNotEmpty()) info += Page.block(app, Core.word("Site"), url)
            if (user.isNotEmpty()) info += Page.block(app, Core.word("Username"), user)
            info += Page.block(app, Core.word("Password"), shownPass)
            if (hasTotp) info += Page.block(app, "2FA", null, codeLeft(id))
            }
            if (breachCount != null) {
                info += Page.block(app, "HIBP", if (breachCount > 0) "Breached ($breachCount)" else "Not found in known breaches")
            }
            if (notes.isNotEmpty()) info += Page.block(app, Core.word("Notes"), notes)

            val actions = ArrayList<View>()
            if (!Look.door) {
                actions += Row(app, R.drawable.lock, if (revealed) Core.word("Hide password") else Core.word("Reveal password")) { reveal() }
                if (user.isNotEmpty()) actions += Row(app, R.drawable.globe, Core.word("Copy Username")) { copyUser() }
                actions += Row(app, R.drawable.key, Core.word("Copy Password")) { copyPass() }
                if (hasTotp) actions += Row(app, R.drawable.shield, Core.word("Copy TOTP")) { copyCode() }
            }
            actions += Row(app, R.drawable.pen, Core.word("Edit login")) {
                app.lay(Ask(app, Core.word("Edit login"), Core.word("Save"), false, null, listOf(
                    "Site URL" to url,
                    "Name" to name,
                    "Username" to user,
                    "Password" to pass,
                    "TOTP secret (optional)" to totp,
                    "Notes" to notes,
                )) { said ->
                    Thread {
                        val r = Core.ask(
                            "vault_save",
                            "id" to id,
                            "edit" to true,
                            "url" to said.getOrNull(0).orEmpty(),
                            "name" to said.getOrNull(1).orEmpty(),
                            "user" to said.getOrNull(2).orEmpty(),
                            "pass" to said.getOrNull(3).orEmpty(),
                            "totp" to said.getOrNull(4).orEmpty(),
                            "notes" to said.getOrNull(5).orEmpty(),
                        )
                        main.post {
                            if (r.optBoolean("ok")) {
                                detail.say(Core.word("Saved to your vault"))
                                detail.refresh()
                                parent.refresh()
                            } else detail.say(r.optString("error", "Could not save"))
                        }
                    }.start()
                })
            }
            actions += Row(app, R.drawable.shield, Core.word("Check breaches (HIBP)")) {
                if (pass.isEmpty()) return@Row
                detail.say(Core.word("Thinking…"))
                Thread {
                    val r = Core.ask("vault_hibp_check", "password" to pass)
                    main.post {
                        if (r.has("error")) {
                            detail.say(r.optString("error"))
                        } else {
                            val c = r.optInt("count", 0)
                            breaches[id] = c
                            detail.say(if (c > 0) "Breached ($c times)" else "Not found in known breaches")
                            detail.refresh()
                            parent.refresh()
                        }
                    }
                }.start()
            }
            actions += Row(app, R.drawable.trash, Core.word("Delete")) {
                app.lay(Ask(app, title, Core.word("Delete"), true) {
                    Thread {
                        Core.ask("vault_delete", "id" to id)
                        main.post {
                            breaches.remove(id)
                            detail.leave()
                            parent.refresh()
                        }
                    }.start()
                })
            }
            listOf(card(app, info), card(app, actions))
        }
    }

    /** Async Bitwarden / Vaultwarden sign-in flow with automatic 2FA prompt support. */
    fun signInBitwarden(page: Page, server: String, email: String, password: String, twoFactor: Pair<Int, String>? = null) {
        page.say(Core.word("Signing in…"))
        Thread {
            val args = arrayListOf<Pair<String, Any?>>(
                "server" to server,
                "email" to email,
                "password" to password,
            )
            if (twoFactor != null) {
                args += "two_factor_provider" to twoFactor.first
                args += "two_factor_token" to twoFactor.second
            }
            val r = Core.ask("bw_login", *args.toTypedArray())
            main.post {
                when {
                    r.optBoolean("ok") -> {
                        app.settled(null)
                        opened()
                        page.say(Core.fill("Signed in to Bitwarden ({n} logins)", "n" to r.optInt("count").toString()))
                        page.refresh()
                    }
                    r.has("two_factor") -> {
                        val prov = r.optJSONArray("two_factor")?.optJSONObject(0)?.optInt("id") ?: 0
                        app.lay(Ask(app, Core.word("Two-factor code"), Core.word("Verify"), false, null, listOf("123456" to "")) { said ->
                            signInBitwarden(page, server, email, password, prov to said[0])
                        })
                    }
                    else -> page.say("Bitwarden: ${r.optString("error", "Sign-in failed")}")
                }
            }
        }.start()
    }
}

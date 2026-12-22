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
    private val main = Handler(Looper.getMainLooper())
    private var pending: Triple<Tab, String, Pair<String, String>>? = null // tab, url, (user, pass)
    private var clearClipRunnable: Runnable? = null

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

    /** Retrieves or creates a 64-byte random device key wrapped with Android Keystore AES-256-GCM. */
    fun loadOrCreateDeviceKey(): String? = runCatching {
        val sp = prefsStore()
        val ivB64 = sp.getString("dk_iv", null)
        val ctB64 = sp.getString("dk_ct", null)
        if (ivB64 != null && ctB64 != null) {
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, keystoreKey(), GCMParameterSpec(128, Base64.decode(ivB64, Base64.NO_WRAP)))
            val raw = cipher.doFinal(Base64.decode(ctB64, Base64.NO_WRAP))
            if (raw.size == 64) return@runCatching Base64.encodeToString(raw, Base64.NO_WRAP)
        }
        val raw = ByteArray(64).also { SecureRandom().nextBytes(it) }
        storeDeviceKey(Base64.encodeToString(raw, Base64.NO_WRAP))
        Base64.encodeToString(raw, Base64.NO_WRAP)
    }.getOrNull()

    fun storeDeviceKey(b64: String) {
        runCatching {
            val raw = Base64.decode(b64, Base64.NO_WRAP)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, keystoreKey())
            val ct = cipher.doFinal(raw)
            prefsStore().edit()
                .putString("dk_iv", Base64.encodeToString(cipher.iv, Base64.NO_WRAP))
                .putString("dk_ct", Base64.encodeToString(ct, Base64.NO_WRAP))
                .apply()
        }
    }

    /** Ensures the self-vault is unlocked when no separate master password is set. */
    fun ensureSelfOpen(): Boolean {
        val st = Core.ask("vault_status")
        if (st.optBoolean("unlocked")) return true
        if (st.optBoolean("has_master")) return false
        val dk = loadOrCreateDeviceKey() ?: return false
        return Core.ask("vault_unlock", "device_key" to dk).optBoolean("ok")
    }

    /** Handles messages posted by `shared/forms.js` (`searchForms`). */
    fun onFormMessage(tab: Tab, raw: String) {
        val keeper = app.prefs.optString("passwords", "browser")
        if (keeper != "browser" && keeper != "bitwarden") return
        val m = runCatching { JSONObject(raw) }.getOrNull() ?: return
        val url = tab.url
        if (!url.startsWith("https://") && !url.startsWith("http://")) return
        when (m.optString("kind")) {
            "sent" -> if (!tab.secret) {
                pending = Triple(tab, url, m.optString("user") to m.optString("pass"))
            }
            "focus" -> {
                if (keeper == "browser") ensureSelfOpen()
                val res = Core.ask("vault_list", "url" to url)
                if (res.optBoolean("locked")) {
                    val label = if (keeper == "bitwarden") "Bitwarden" else "Vault"
                    showAccounts(tab, emptyList(), label)
                    return
                }
                val arr = res.optJSONArray("items") ?: JSONArray()
                val users = (0 until arr.length()).map { arr.getJSONObject(it).optString("user") }
                showAccounts(tab, users, null)
            }
            "fill" -> {
                val user = m.optString("user")
                val res = Core.ask("vault_list", "url" to url)
                val arr = res.optJSONArray("items") ?: return
                val id = (0 until arr.length()).map { arr.getJSONObject(it) }.firstOrNull { it.optString("user") == user }?.optString("id") ?: return
                val sec = Core.ask("vault_get", "id" to id, "url" to url)
                val pass = sec.optString("pass")
                if (sec.has("pass") && tab.url == url) {
                    val js = "window.__searchFill && window.__searchFill(${JSONObject.quote(user)}, ${JSONObject.quote(pass)})"
                    tab.view?.evaluateJavascript(js) {}
                }
            }
            "unlock" -> {
                Settings(app).open()
            }
        }
    }

    private fun showAccounts(tab: Tab, users: List<String>, locked: String?) {
        val uJson = JSONArray(users).toString()
        val lJson = if (locked == null) "null" else JSONObject.quote(locked)
        tab.view?.evaluateJavascript("window.__searchAccounts && window.__searchAccounts($uJson, $lJson)") {}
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
        cm.setPrimaryClip(ClipData.newPlainText("password", secret))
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

    /** Full Vault List page (Self-Vault or synced Bitwarden/Vaultwarden items). */
    fun listPage(): Page = Page(app, { Core.word("Passwords") }) { page ->
        val keeper = app.prefs.optString("passwords", "browser")
        if (keeper == "browser") ensureSelfOpen()
        val res = Core.ask("vault_search", "text" to "")
        val locked = res.optBoolean("locked")
        val items = res.optJSONArray("items") ?: JSONArray()
        val top = card(app, listOf(
            Row(app, R.drawable.plus, Core.word("Generate")) {
                val pw = Core.ask("vault_generate", "length" to 20).optString("password")
                copySecret(pw)
            },
            Row(app, R.drawable.lock, Core.word("Lock")) {
                Core.ask("vault_lock")
                page.say(Core.word("Vault locked"))
                page.refresh()
            },
        ))
        if (locked) {
            return@Page listOf(top, card(app, listOf(
                Row(app, R.drawable.lock, Core.word("Vault is locked"), Core.word("Unlock in Settings › Passwords")) {
                    app.lay(Ask(app, Core.word("Unlock vault"), Core.word("Unlock"), false, null, listOf(Core.word("Master password") to "")) { said ->
                        Thread {
                            val r = Core.ask("vault_unlock", "password" to said[0])
                            main.post {
                                if (r.optBoolean("ok")) page.refresh() else page.say(r.optString("error", "Failed"))
                            }
                        }.start()
                    })
                }
            )))
        }
        val rows = ArrayList<View>()
        for (i in 0 until items.length()) {
            val one = items.getJSONObject(i)
            val id = one.optString("id")
            val host = one.optString("host").removePrefix("www.")
            val user = one.optString("user")
            val hasTotp = one.optBoolean("has_totp")
            rows += Row(app, R.drawable.key, host.ifEmpty { one.optString("name") }, user.ifEmpty { null }, Row.End.Chevron) {
                val actions = ArrayList<View>()
                actions += Row(app, R.drawable.key, Core.word("Copy Password")) {
                    val sec = Core.ask("vault_get", "id" to id)
                    if (sec.has("pass")) copySecret(sec.optString("pass"))
                }
                if (hasTotp) {
                    actions += Row(app, R.drawable.shield, Core.word("Copy TOTP")) {
                        val sec = Core.ask("vault_get", "id" to id)
                        if (sec.has("totp") && !sec.isNull("totp")) copySecret(sec.optString("totp"))
                    }
                }
                actions += Row(app, R.drawable.trash, Core.word("Delete")) {
                    Thread {
                        Core.ask("vault_delete", "id" to id)
                        main.post { page.refresh() }
                    }.start()
                }
                app.lay(Page(app, { host.ifEmpty { one.optString("name") } }) { listOf(card(app, actions)) })
            }
        }
        if (rows.isEmpty()) {
            rows += Page.block(app, Core.word("No saved passwords yet"), Core.word("Sign in to a site or add logins in your vault"))
        }
        listOf(top, card(app, rows))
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

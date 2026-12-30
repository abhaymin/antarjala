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
            Row(app, R.drawable.cloud, Core.word("Sync"), end = Row.End.Chevron, act = go(::sync)),
            Row(app, R.drawable.sparkles, Core.word("AI Assistant"), end = Row.End.Chevron, act = go(::ai)),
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
            card(app, listOfNotNull(
                if (Look.door) null else Page.block(app, Core.word("Address bar"), Core.word("Where the bar sits"),
                    Page.choices(app, listOf("bottom" to Core.word("Bottom"), "top" to Core.word("Top")), prefs.optString("bar", "bottom")) { set("bar", it, page) }),
                Page.block(app, Core.word("The page"), Core.word("As a card leaves a little room around the page, with rounded corners"),
                    Page.choices(app, listOf("card" to Core.word("As a card"), "edge" to Core.word("Edge to edge")), if (prefs.optBoolean("page_card", true)) "card" else "edge") {
                        set("page_card", it == "card", page)
                    }),
            )),
            card(app, background),
            card(app, listOf(
                toggle(Core.word("Site tiles on a new tab"), Core.word("The sites in the Home folder of your bookmarks"), "tiles", page),
                toggle(Core.word("Show how far you've read"), Core.word("The tab in front fills as you scroll down its page"), "shows_reading", page),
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

    private fun passwords(): Page = Page(app, { Core.word("Passwords") }) { page ->
        val keeper = prefs.optString("passwords", "browser")
        val saving = prefs.optString("password_saving", "save")
        val lockMins = prefs.optInt("vault_lock_minutes", 15).toString()
        val clipSecs = prefs.optInt("vault_clipboard_seconds", 30).toString()
        val cards = ArrayList<View>()
        cards += card(app, listOf(
            Page.block(app, Core.word("Who keeps your passwords"), Core.word("Choose a password manager to have it save and fill sign-ins instead"),
                Page.choices(app, listOf(
                    "browser" to Core.word("This browser"),
                    "bitwarden" to "Bitwarden / Vaultwarden",
                    "system" to Core.word("This phone"),
                ), keeper) { set("passwords", it, page) })
        ))
        if (keeper == "browser" || keeper == "bitwarden") {
            cards += card(app, listOf(
                Page.block(app, Core.word("When you sign in"), Core.word("Save new and changed passwords on their own, with Undo, or ask each time"),
                    Page.choices(app, listOf("save" to Core.word("Save on its own"), "ask" to Core.word("Ask each time")), saving) { set("password_saving", it, page) }),
                Page.block(app, Core.word("Auto-lock vault"), Core.word("Locks your passwords automatically after you step away"),
                    Page.choices(app, listOf("5" to "5 min", "15" to "15 min", "30" to "30 min", "60" to Core.word("An hour"), "0" to Core.word("Never")), lockMins) { set("vault_lock_minutes", it.toInt(), page) }),
                Page.block(app, Core.word("Clipboard auto-clear"), Core.word("Clears a copied password from the clipboard after a short time"),
                    Page.choices(app, listOf("15" to "15 s", "30" to "30 s", "60" to "60 s"), clipSecs) { set("vault_clipboard_seconds", it.toInt(), page) }),
                toggle(Core.word("HTTPS only"), Core.word("Fill passwords on secure https sites only"), "vault_require_https", page),
            ))
        }
        when (keeper) {
            "browser" -> {
                val unlocked = app.vault.ensureSelfOpen()
                val st = Core.ask("vault_status")
                val hr = st.optJSONObject("health")
                val desc = if (unlocked) {
                    val w = hr?.optInt("weak") ?: 0
                    val r = hr?.optInt("reused") ?: 0
                    if (w > 0 || r > 0) {
                        Core.fill("{n} saved logins. {w} short, {r} reused.", "n" to (hr?.optInt("total") ?: 0).toString(), "w" to w.toString(), "r" to r.toString())
                    } else {
                        Core.fill("{n} saved logins, encrypted on this device", "n" to (hr?.optInt("total") ?: 0).toString())
                    }
                } else if (st.optBoolean("has_master")) Core.word("Locked. Enter your master password to unlock")
                else Core.word("Your saved passwords are here, but their key can't be read. Unlock your device's keyring, then try again.")
                val rows = ArrayList<View>()
                rows += Page.block(app, Core.word("Saved passwords"), desc)
                rows += Row(app, R.drawable.key, Core.word("Show"), end = Row.End.Chevron) { app.lay(app.vault.listPage()) }
                rows += Row(app, R.drawable.shield, Core.word("Check breaches (HIBP)"), end = Row.End.Chevron) { app.lay(app.vault.listPage()) }
                rows += Row(app, R.drawable.plus, Core.word("Generate")) {
                    val pw = Core.ask("vault_generate", "length" to 20).optString("password")
                    app.vault.copySecret(pw)
                }
                rows += Row(app, R.drawable.plus, Core.word("Passphrase")) {
                    app.vault.copySecret(Core.ask("vault_generate", "words" to 6).optString("password"))
                }
                if (unlocked || st.optBoolean("has_master")) rows += Row(app, R.drawable.lock, Core.word("Master password"), Core.word("Lock your saved passwords with a master password")) {
                    val fields = if (st.optBoolean("has_master")) listOf(Core.word("Master password") to "", Core.word("New master password") to "") else listOf(Core.word("New master password") to "")
                    app.lay(Ask(app, Core.word("Master password"), Core.word("Save"), false, null, fields) { said ->
                        Thread {
                            val cur = if (st.optBoolean("has_master")) said[0] else ""
                            val next = if (st.optBoolean("has_master")) said[1] else said[0]
                            val r = app.vault.setMaster(cur, next)
                            app.runOnUiThread {
                                if (r.optBoolean("ok")) {
                                    r.optString("device_key").takeIf { it.isNotEmpty() }?.let { app.vault.storeDeviceKey(it) }
                                    page.say(Core.word("Master password updated"))
                                    page.refresh()
                                } else page.say(r.optString("error", "Failed"))
                            }
                        }.start()
                    })
                }
                rows += Row(app, R.drawable.lock, Core.word("Lock")) {
                    Core.ask("vault_lock")
                    page.say(Core.word("Vault locked"))
                    page.refresh()
                }
                cards += card(app, rows)
            }
            "bitwarden" -> {
                val st = Core.ask("vault_status")
                val connected = st.optBoolean("bw_connected")
                val unlocked = st.optBoolean("bw_unlocked")
                val server = prefs.optString("bitwarden_server", "https://vault.bitwarden.com")
                val email = st.optString("bw_email", prefs.optString("bitwarden_email"))
                val rows = ArrayList<View>()
                rows += Page.block(app, Core.word("Server URL"), Core.word("Sign in directly to Bitwarden or your own Vaultwarden server, with no extension"),
                    Page.choices(app, listOf("https://vault.bitwarden.com" to "Bitwarden US", "https://vault.bitwarden.eu" to "Bitwarden EU"), server) { set("bitwarden_server", it, page) })
                rows += Row(app, R.drawable.globe, Core.word("Custom"), server) {
                    app.lay(Ask(app, Core.word("Server URL"), Core.word("Save"), false, null, listOf("https://vault.example.org" to server)) { said ->
                        val no = app.set("bitwarden_server", said[0])
                        if (no != null) page.say(no)
                        page.refresh()
                    })
                }
                if (connected) {
                    val desc = if (unlocked) Core.fill("Signed in as {email} ({n} logins)", "email" to email, "n" to st.optInt("bw_count").toString())
                        else Core.fill("Signed in as {email} (locked)", "email" to email)
                    rows += Page.block(app, "Bitwarden", desc)
                    if (unlocked) {
                        rows += Row(app, R.drawable.key, Core.word("Show"), end = Row.End.Chevron) { app.lay(app.vault.listPage()) }
                        rows += Row(app, R.drawable.retry, Core.word("Sync")) {
                            Thread {
                                val r = Core.ask("bw_sync")
                                app.runOnUiThread {
                                    if (r.optBoolean("ok")) page.say(Core.fill("Synced {n} logins from Bitwarden", "n" to r.optInt("count").toString()))
                                    else page.say("Bitwarden: ${r.optString("error")}")
                                    page.refresh()
                                }
                            }.start()
                        }
                        rows += Row(app, R.drawable.lock, Core.word("Lock")) {
                            Core.ask("vault_lock")
                            page.refresh()
                        }
                    } else {
                        rows += Row(app, R.drawable.key, Core.word("Unlock")) {
                            app.lay(Ask(app, Core.word("Unlock Bitwarden"), Core.word("Unlock"), false, null, listOf(Core.word("Master password") to "")) { said ->
                                Thread {
                                    val r = Core.ask("vault_unlock", "keeper" to "bitwarden", "password" to said[0])
                                    app.runOnUiThread {
                                        if (r.optBoolean("ok")) { app.vault.opened(); page.refresh() } else page.say("Bitwarden: ${r.optString("error")}")
                                    }
                                }.start()
                            })
                        }
                    }
                    rows += Row(app, R.drawable.trash, Core.word("Sign out")) {
                        Core.ask("bw_logout")
                        app.vault.keepPasskeyKey()
                        page.say(Core.word("Signed out of Bitwarden"))
                        page.refresh()
                    }
                } else {
                    rows += Row(app, R.drawable.check, Core.word("Sign in"), Core.word("Your master password stays on this device. Only a proof of it is sent to sign in.")) {
                        app.lay(Ask(app, "Bitwarden / Vaultwarden", Core.word("Sign in"), false, null,
                            listOf("you@example.com" to email, Core.word("Master password") to "")) { said ->
                            app.vault.signInBitwarden(page, server, said[0], said[1])
                        })
                    }
                }
                rows += toggle(Core.word("Ask for the master password for passkeys"),
                    Core.word("Off, your yes is enough, even while Bitwarden is locked: its key is then kept in this device's keyring"), "passkey_password", page)
                cards += card(app, rows)
            }
            else -> {
                cards += card(app, listOf(
                    Page.block(app, Core.word("Who keeps your passwords"), Core.fill("Your phone fills them in from the password manager chosen in its settings. {app} keeps none.")),
                    Row(app, R.drawable.gear, Core.word("Open the phone's settings")) {
                        runCatching { app.startActivity(Intent(android.provider.Settings.ACTION_REQUEST_SET_AUTOFILL_SERVICE, Uri.parse("package:${app.packageName}"))) }
                            .onFailure { app.startActivity(Intent(android.provider.Settings.ACTION_SETTINGS)) }
                    },
                ))
            }
        }
        cards
    }

    private fun sync(): Page = Page(app, { Core.word("Sync") }) { page ->
        val mode = prefs.optString("sync_mode", "off")
        val st = Core.ask("sync_status")
        val cards = mutableListOf<View>()
        val providers = listOf(
            "off" to Core.word("Off"),
            "folder" to Core.word("Folder"),
            "gdrive" to "Google Drive",
            "onedrive" to "OneDrive",
            "icloud" to "iCloud+",
            "dropbox" to "Dropbox",
            "webdav" to Core.word("WebDAV"),
            "sftp" to "SSH / SFTP",
            "ftp" to "FTP / FTPS",
            "smb" to "SMB",
            "nfs" to "NFS",
        )
        cards += card(app, listOf(
            Page.block(app, Core.word("Sync method"), Core.word("Encrypts bookmarks, keywords, hidden items and open tabs on this device before syncing"),
                Page.choices(app, providers, mode) {
                    set("sync_mode", it, page)
                })
        ))
        if (mode != "off") {
            val rows = mutableListOf<View>()
            val isOAuth = mode in listOf("gdrive", "onedrive", "dropbox")
            if (isOAuth) {
                rows += Row(app, R.drawable.globe, Core.word("Connect account"),
                    if (st.optBoolean("oauth_connected")) Core.word("Connected") else Core.word("Sign in with OAuth PKCE or paste an access token. Only encrypted snapshots are uploaded.")) {
                    val cid = prefs.optString("sync_oauth_client_id")
                    Thread {
                        val r = Core.ask("sync_oauth_start", "provider" to mode, "client_id" to cid)
                        app.runOnUiThread {
                            val url = r.optString("auth_url")
                            if (url.isNotEmpty()) {
                                app.open(url, false)
                                while (app.layers.isNotEmpty()) app.away(app.layers.last())
                            } else {
                                page.say(r.optString("error", "OAuth error"))
                            }
                        }
                    }.start()
                }
            }
            if (mode == "ftp") {
                rows += toggle(Core.word("Require FTPS (TLS)"), Core.word("Encrypt FTP control and data connections with TLS"), "sync_ftp_tls", page)
            }
            rows += toggle(Core.word("Include encrypted vault"), Core.word("Sync vault.enc alongside bookmarks. It stays encrypted with your master password"), "sync_include_vault", page)
            val interval = prefs.optInt("sync_interval_minutes", 0).toString()
            rows += Page.block(app, Core.word("Auto-sync"), Core.word("Automatically sync on a schedule while the browser is open"),
                Page.choices(app, listOf(
                    "0" to Core.word("Off"),
                    "5" to "5m",
                    "15" to "15m",
                    "30" to "30m",
                    "60" to "60m",
                ), interval) { set("sync_interval_minutes", it.toInt(), page) })
            val setupNote = when {
                st.optBoolean("configured") -> st.optString("device_name")
                isOAuth -> Core.word("Sign in with OAuth PKCE or paste an access token. Only encrypted snapshots are uploaded.")
                mode == "icloud" -> Core.word("Uses your local iCloud+ Drive folder (leave path blank to auto-detect on Mac/Windows).")
                mode == "sftp" -> Core.word("Syncs over SSH/SFTP using your SSH key or password. Credentials stay private on this device.")
                mode == "ftp" -> Core.word("Connects directly over explicit FTPS (TLS) or FTP on trusted LANs.")
                mode == "smb" -> Core.word("Auto-detects mounted SMB shares or connects with smbclient / Windows UNC.")
                mode == "nfs" -> Core.word("Auto-detects mounted NFS exports or uses the local mount path you enter.")
                else -> Core.word("Use any synced folder (Syncthing, Nextcloud, Drive) or a self-hosted WebDAV server.")
            }
            rows += Row(app, R.drawable.key, Core.word("Setup"), setupNote) {
                val fields: List<Pair<String, String>> = when (mode) {
                    "folder", "icloud" -> listOf(
                        Core.word("Folder path") to prefs.optString("sync_folder"),
                        "Encryption passphrase" to "",
                    )
                    "gdrive", "onedrive", "dropbox" -> listOf(
                        "OAuth Client ID" to prefs.optString("sync_oauth_client_id"),
                        "Access token (optional)" to "",
                        "Encryption passphrase" to "",
                    )
                    "sftp" -> listOf(
                        "Host" to prefs.optString("sync_nas_host"),
                        "Port (22)" to prefs.optInt("sync_nas_port", 0).let { if (it == 0) "" else it.toString() },
                        "Username" to prefs.optString("sync_nas_user"),
                        "Password" to "",
                        "Remote path" to prefs.optString("sync_nas_path"),
                        "Encryption passphrase" to "",
                    )
                    "ftp" -> listOf(
                        "Host" to prefs.optString("sync_nas_host"),
                        "Port (21)" to prefs.optInt("sync_nas_port", 0).let { if (it == 0) "" else it.toString() },
                        "Username" to prefs.optString("sync_nas_user"),
                        "Password" to "",
                        "Remote path" to prefs.optString("sync_nas_path"),
                        "Encryption passphrase" to "",
                    )
                    "smb" -> listOf(
                        "Host" to prefs.optString("sync_nas_host"),
                        "Share" to prefs.optString("sync_nas_share"),
                        "Username" to prefs.optString("sync_nas_user"),
                        "Password" to "",
                        "Path / mount" to prefs.optString("sync_nas_path"),
                        "Encryption passphrase" to "",
                    )
                    "nfs" -> listOf(
                        "Host" to prefs.optString("sync_nas_host"),
                        "Export" to prefs.optString("sync_nas_share"),
                        "Mount path" to prefs.optString("sync_nas_path"),
                        "Encryption passphrase" to "",
                    )
                    else -> listOf(
                        Core.word("Server URL") to prefs.optString("sync_webdav_url"),
                        "Username" to prefs.optString("sync_webdav_user"),
                        "WebDAV password" to "",
                        "Encryption passphrase" to "",
                    )
                }
                app.lay(Ask(app, Core.word("Sync"), Core.word("Save & sync"), false, null, fields) { said ->
                    val base = mutableListOf<Pair<String, Any>>(
                        "mode" to mode,
                        "include_vault" to prefs.optBoolean("sync_include_vault"),
                        "ftp_tls" to prefs.optBoolean("sync_ftp_tls", true),
                    )
                    when (mode) {
                        "folder", "icloud" -> {
                            base += "folder" to said[0]
                            base += "passphrase" to said[1]
                        }
                        "gdrive", "onedrive", "dropbox" -> {
                            base += "oauth_client_id" to said[0]
                            base += "oauth_token" to said[1]
                            base += "passphrase" to said[2]
                        }
                        "sftp", "ftp" -> {
                            base += "nas_host" to said[0]
                            base += "nas_port" to (said[1].toIntOrNull() ?: 0)
                            base += "nas_user" to said[2]
                            base += "nas_pass" to said[3]
                            base += "nas_path" to said[4]
                            base += "passphrase" to said[5]
                        }
                        "smb" -> {
                            base += "nas_host" to said[0]
                            base += "nas_share" to said[1]
                            base += "nas_user" to said[2]
                            base += "nas_pass" to said[3]
                            base += "nas_path" to said[4]
                            base += "passphrase" to said[5]
                        }
                        "nfs" -> {
                            base += "nas_host" to said[0]
                            base += "nas_share" to said[1]
                            base += "nas_path" to said[2]
                            base += "passphrase" to said[3]
                        }
                        else -> {
                            base += "webdav_url" to said[0]
                            base += "webdav_user" to said[1]
                            base += "webdav_pass" to said[2]
                            base += "passphrase" to said[3]
                        }
                    }
                    Thread {
                        val r = Core.ask("sync_configure", *base.toTypedArray())
                        if (r.has("error")) {
                            app.runOnUiThread { page.say(r.optString("error")) }
                        } else {
                            val sr = Core.ask("sync_now")
                            app.runOnUiThread {
                                if (sr.has("error")) page.say(sr.optString("error")) else page.say(Core.word("Sync complete"))
                                page.refresh()
                            }
                        }
                    }.start()
                })
            }
            if (st.optBoolean("configured")) {
                rows += Row(app, R.drawable.reload, Core.word("Sync now")) {
                    Thread {
                        val sr = Core.ask("sync_now")
                        app.runOnUiThread {
                            if (sr.has("error")) page.say(sr.optString("error")) else page.say(Core.word("Sync complete"))
                            page.refresh()
                        }
                    }.start()
                }
            }
            rows += Row(app, R.drawable.trash, Core.word("Reset")) {
                Core.ask("sync_reset")
                page.say(Core.word("Sync reset"))
                page.refresh()
            }
            cards += card(app, rows)

            val devs = Core.ask("sync_devices").optJSONArray("devices")
            if (devs != null && devs.length() > 0) {
                val tabRows = mutableListOf<View>()
                for (i in 0 until devs.length()) {
                    val d = devs.optJSONObject(i) ?: continue
                    val name = d.optString("device_name")
                    val tabs = d.optJSONArray("tabs") ?: continue
                    for (j in 0 until minOf(tabs.length(), 6)) {
                        val t = tabs.optJSONObject(j) ?: continue
                        val url = t.optString("url")
                        val title = t.optString("title").ifEmpty { url }
                        tabRows += Row(app, R.drawable.globe, title, name) {
                            app.open(url, false)
                            while (app.layers.isNotEmpty()) app.away(app.layers.last())
                        }
                    }
                }
                if (tabRows.isNotEmpty()) cards += card(app, tabRows)
            }
        }
        cards
    }

    private fun ai(): Page = Page(app, { Core.word("AI Assistant") }) { page ->
        val enabled = prefs.optBoolean("ai_enabled")
        val prov = prefs.optString("ai_provider", "ollama")
        val cards = mutableListOf<View>()
        cards += card(app, listOf(
            toggle(Core.word("Enable AI assistant"), Core.word("Summarize pages, ask questions, or tidy tabs. Off until switched on"), "ai_enabled", page)
        ))
        if (enabled) {
            // Five names don't fit side by side on a phone: one row each, as the languages are.
            cards += card(app, listOf(Page.block(app, Core.word("Provider"), Core.word("Run locally with Ollama or bring your own API key"))) +
                listOf("ollama" to Core.word("Ollama (Local)"), "gemini" to "Gemini", "openai" to "OpenAI", "anthropic" to "Anthropic", "openrouter" to "OpenRouter").map { (id, name) ->
                    Row(app, null, name, end = Row.End.Check(id == prov)) { if (id != prov) set("ai_provider", id, page) }
                })
            cards += card(app, listOf(
                Row(app, R.drawable.sparkles, Core.word("Open AI Chat"), Core.word("Multi-turn chat across sites"), Row.End.Chevron) {
                    app.lay(AiChat(app))
                },
                Row(app, R.drawable.key, Core.word("Connection"), prefs.optString("ai_model", "llama3.2")) {
                    val fields = listOf(
                        Core.word("Server URL") to prefs.optString("ai_endpoint", "http://127.0.0.1:11434"),
                        Core.word("Model") to prefs.optString("ai_model", "llama3.2"),
                        Core.word("API key") to "",
                    )
                    app.lay(Ask(app, Core.word("AI Assistant"), Core.word("Save"), false, null, fields) { said ->
                        app.set("ai_endpoint", said[0])
                        app.set("ai_model", said[1])
                        if (said.size > 2 && said[2].isNotEmpty()) {
                            Core.ask("ai_set_key", "provider" to prov, "key" to said[2])
                            page.say(Core.word("API key saved privately"))
                        }
                        page.refresh()
                    })
                },
            ) + (if (app.front.url.isEmpty()) emptyList() else listOf(
                // Only with a page open: what is read is that page.
                Row(app, R.drawable.sparkles, Core.word("Summarize page")) {
                    withPage(page, Core.word("Summarize page")) { title, url, text -> Core.ask("ai_summarize", "title" to title, "url" to url, "text" to text) }
                },
                Row(app, R.drawable.sparkles, Core.word("Ask")) {
                    app.lay(Ask(app, Core.word("AI Assistant"), Core.word("Ask"), false, null, listOf(Core.word("Ask about this page…") to "")) { said ->
                        val q = said[0].trim()
                        if (q.isNotEmpty()) withPage(page, q) { title, url, text ->
                            Core.ask("ai_ask", "question" to q, "pages" to org.json.JSONArray().put(org.json.JSONObject().put("title", title).put("url", url).put("text", text)))
                        }
                    })
                },
                Row(app, R.drawable.tabs, Core.word("Compare tabs")) {
                    val pages = org.json.JSONArray()
                    app.tabs.filter { !it.secret && (it.url.startsWith("http://") || it.url.startsWith("https://")) }.forEach { t ->
                        pages.put(org.json.JSONObject().put("title", t.title).put("url", t.url).put("text", "${t.title}\n${t.url}"))
                    }
                    if (pages.length() == 0) {
                        page.say(Core.word("No open web tabs to tidy"))
                    } else {
                        page.say(Core.word("Thinking…"))
                        Thread {
                            val r = Core.ask("ai_compare", "pages" to pages)
                            app.runOnUiThread {
                                val msg = if (r.has("answer")) r.optString("answer") else r.optString("error")
                                app.lay(Page(app, { Core.word("Compare tabs") }) { listOf(card(app, listOf(Page.block(app, Core.word("Compare tabs"), msg)))) })
                            }
                        }.start()
                    }
                },
                Row(app, R.drawable.tabs, Core.word("Tidy tabs")) {
                    val tabArr = org.json.JSONArray()
                    app.tabs.filter { !it.secret && (it.url.startsWith("http://") || it.url.startsWith("https://")) }.forEachIndexed { idx, t ->
                        tabArr.put(org.json.JSONObject().put("id", idx + 1).put("title", t.title).put("url", t.url))
                    }
                    if (tabArr.length() == 0) {
                        page.say(Core.word("No open web tabs to tidy"))
                    } else {
                        page.say(Core.word("Thinking…"))
                        Thread {
                            val r = Core.ask("ai_tidy_tabs", "tabs" to tabArr)
                            app.runOnUiThread {
                                val sugs = r.optJSONArray("suggestions")
                                val msg = if (sugs != null) {
                                    (0 until sugs.length()).joinToString("\n") { i ->
                                        val s = sugs.getJSONObject(i)
                                        "• ${s.optString("group")}: ${s.optString("clean_title")}"
                                    }.ifEmpty { Core.word("No open web tabs to tidy") }
                                } else {
                                    r.optString("error")
                                }
                                app.lay(Page(app, { Core.word("Tidy tabs") }) { listOf(card(app, listOf(Page.block(app, Core.word("Tidy tabs"), msg)))) })
                            }
                        }.start()
                    }
                },
            )))
        }
        cards
    }

    /** The front page's text, then [ask] on a thread, and its answer or error on a page of its own. */
    private fun withPage(page: Page, heading: String, ask: (String, String, String) -> org.json.JSONObject) {
        val view = app.page ?: return
        page.say(Core.word("Thinking…"))
        view.evaluateJavascript("JSON.stringify({title:document.title,url:location.href,text:(document.body&&document.body.innerText||'').slice(0,24000)})") { said ->
            val got = runCatching { org.json.JSONObject(org.json.JSONTokener(said).nextValue() as String) }.getOrNull()
            val title = got?.optString("title").orEmpty().ifEmpty { app.front.title }
            val url = got?.optString("url").orEmpty().ifEmpty { app.front.url }
            val text = got?.optString("text").orEmpty()
            Thread {
                val r = ask(title, url, text)
                app.runOnUiThread {
                    val msg = if (r.has("answer")) r.optString("answer") else r.optString("error")
                    app.lay(Page(app, { Core.word("AI Assistant") }) { listOf(card(app, listOf(Page.block(app, heading, msg)))) })
                }
            }.start()
        }
    }

    // Android carries its own WebKit, so the iPhone's line about the phone's own engine is not said here.
    private fun about(): Page = Page(app, { Core.word("About") }) {
        val version = app.packageManager.getPackageInfo(app.packageName, 0).versionName.orEmpty()
        listOf(card(app, listOf(
            Page.block(app, "${app.applicationInfo.loadLabel(app.packageManager)} $version"),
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
        // The language alone: a copy of everything would keep the screen's size, and light or dark, as they were at the start.
        val config = android.content.res.Configuration().apply { setLocale(locale); setLayoutDirection(locale) }
        return base.createConfigurationContext(config)
    }
}

import Foundation
import Security
import UIKit
import UniformTypeIdentifiers
import WebKit

/// Unified Self Password Manager & Direct Zero-Plugin Bitwarden/Vaultwarden controller for iOS.
/// All crypto, encryption, TLS, and sync live in `antarjala-core` (`core/src/vault.rs`, `core/src/bitwarden.rs`).
/// Device key wrapping uses the iOS Keychain (`kSecAttrAccessibleWhenUnlockedThisDeviceOnly`).
@MainActor
final class Vault {
    private unowned let app: Screen
    private let keychainAccount = "antarjala_vault_device_key", bitwardenAccount = "antarjala_bitwarden_key"
    private let keychainService = "antarjala.vault"
    private var pending: (tab: Tab, url: String, user: String, pass: String)?
    private var lastUserByTab: [ObjectIdentifier: (host: String, user: String)] = [:]
    var breaches: [String: Int] = [:]
    static let world = WKContentWorld.world(name: "searchForms")

    init(_ app: Screen) { self.app = app }

    #if SELFTEST
    /// What the Keychain says to everything, where a test wants it to refuse.
    var refuses: OSStatus?
    private(set) var lost: String?
    func lose() { lost = kept(keychainAccount); keep(keychainAccount, nil) }
    func find() { if let lost { keep(keychainAccount, lost) } }
    var hasKey: Bool { kept(keychainAccount) != nil }
    #endif

    private func kept(_ account: String) -> String? { read(account).value }

    /// What is kept, or why not: only `errSecItemNotFound` says that there is nothing.
    private func read(_ account: String) -> (value: String?, status: OSStatus) {
        #if SELFTEST
        if let refuses { return (nil, refuses) }
        #endif
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        return ((item as? Data).flatMap { String(data: $0, encoding: .utf8) }, status)
    }

    @discardableResult
    func storeDeviceKey(_ b64: String) -> Bool { keep(keychainAccount, b64) }

    /// Kept for this device alone, and read only while it is unlocked; nothing takes away what there was.
    /// Written over in place, so that what there was stays where the new one is refused.
    @discardableResult
    private func keep(_ account: String, _ b64: String?) -> Bool {
        #if SELFTEST
        if refuses != nil { return false }
        #endif
        let match: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: account,
        ]
        guard let b64 else { return SecItemDelete(match as CFDictionary) == errSecSuccess }
        let new: [String: Any] = [
            kSecValueData as String: Data(b64.utf8),
            kSecAttrAccessible as String: kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
        ]
        var status = SecItemUpdate(match as CFDictionary, new as CFDictionary)
        if status == errSecItemNotFound { status = SecItemAdd(match.merging(new) { $1 } as CFDictionary, nil) }
        return status == errSecSuccess
    }

    /// Bitwarden's key, there only where passkeys work without the master password.
    var passkeyKey: String? { kept(bitwardenAccount) }

    /// Keeps the open vault's key where passkeys work without the master password, and takes it away where they don't.
    func keepPasskeyKey() {
        let wanted = !(app.prefs["passkey_password"] as? Bool ?? true) && app.prefs["passwords"] as? String == "bitwarden"
        guard wanted, Core.ask("vault_status")["bw_connected"] as? Bool == true else { keep(bitwardenAccount, nil); return }
        if let key = Core.ask("bw_key")["key"] as? String { keep(bitwardenAccount, key) }
    }

    /// Bitwarden was opened, or signed in to.
    func opened() { if !(app.prefs["passkey_password"] as? Bool ?? true) { keepPasskeyKey() } }

    /// A new key is made only where the Keychain has none and no vault needs one: a key that can't be read now
    /// may still be the one every saved password needs.
    func ensureSelfOpen() -> Bool {
        let st = Core.ask("vault_status")
        if st["unlocked"] as? Bool == true { return true }
        if st["has_master"] as? Bool == true { return false }
        let had = read(keychainAccount)
        if let dk = had.value { return Core.ask("vault_unlock", ["device_key": dk])["ok"] as? Bool == true }
        guard had.status == errSecItemNotFound, st["has_file"] as? Bool == false else { return false }
        var bytes = [UInt8](repeating: 0, count: 64)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else { return false }
        let b64 = Data(bytes).base64EncodedString()
        return storeDeviceKey(b64) && Core.ask("vault_unlock", ["device_key": b64])["ok"] as? Bool == true
    }

    /// Sets the master password, or takes it away where `next` is empty. Without one the vault opens by the key in the
    /// Keychain alone, so that is kept first. A vault that isn't open has no logins to write: it is left as it is.
    func setMaster(_ current: String, _ next: String, then: @escaping (String?) -> Void) {
        let hasMaster = Core.ask("vault_status")["has_master"] as? Bool == true
        guard hasMaster || ensureSelfOpen() else { return then(Core.word("Vault locked")) }
        let set = {
            Core.later("vault_set_master", ["current": current, "next": next], { $0 }) { [weak self] r in
                guard r["ok"] as? Bool == true else { return then(r["error"] as? String ?? "Failed") }
                if let dk = r["device_key"] as? String, !dk.isEmpty { self?.storeDeviceKey(dk) }
                then(nil)
            }
        }
        guard hasMaster, next.isEmpty else { return set() }
        Core.later("vault_unlock", ["keeper": "browser", "password": current], { $0 }) { [weak self] r in
            guard let self else { return }
            guard r["ok"] as? Bool == true else { return then(r["error"] as? String ?? "Failed") }
            guard let dk = Core.ask("vault_device_key")["device_key"] as? String, storeDeviceKey(dk) else { return then("Could not save") }
            set()
        }
    }

    /// The site of the page that wrote, as `location.origin` says it. Never the tab's address: that may already be
    /// the next page's while this one still shows.
    static func origin(_ message: WKScriptMessage) -> String? {
        let from = message.frameInfo.securityOrigin
        guard message.frameInfo.isMainFrame, ["https", "http"].contains(from.`protocol`), !from.host.isEmpty else { return nil }
        let usual = from.port == 0 || from.port == (from.`protocol` == "https" ? 443 : 80)
        return "\(from.`protocol`)://\(from.host)" + (usual ? "" : ":\(from.port)")
    }

    func onFormMessage(_ tab: Tab, _ message: WKScriptMessage) {
        let keeper = app.prefs["passwords"] as? String ?? "browser"
        guard keeper == "browser" || keeper == "bitwarden",
              let raw = message.body as? String,
              let m = (try? JSONSerialization.jsonObject(with: Data(raw.utf8))) as? [String: Any],
              let origin = Self.origin(message) else { return }
        let url = origin + "/"
        let mode = (m["mode"] as? String) == "totp" ? "totp" : "pass"
        let auto = m["auto"] as? Bool ?? false
        let curHost = Core.ask("host", ["url": url])["text"] as? String ?? ""
        let prefer: String = {
            guard let prev = lastUserByTab[ObjectIdentifier(tab)], !prev.host.isEmpty, !curHost.isEmpty else { return "" }
            return (prev.host == curHost || curHost.hasSuffix(".\(prev.host)") || prev.host.hasSuffix(".\(curHost)")) ? prev.user : ""
        }()
        switch m["kind"] as? String {
        case "named":   // the first step of a sign-in: who, with the password on the next page
            if !curHost.isEmpty { lastUserByTab[ObjectIdentifier(tab)] = (curHost, m["user"] as? String ?? "") }
        case "sent":
            if !tab.secret {
                let said = m["user"] as? String ?? "", user = said.isEmpty ? prefer : said
                if !user.isEmpty && !curHost.isEmpty { lastUserByTab[ObjectIdentifier(tab)] = (curHost, user) }
                pending = (tab, url, user, m["pass"] as? String ?? "")
            }
        case "focus":
            if keeper == "browser" { _ = ensureSelfOpen() }
            let res = Core.ask("vault_list", ["url": url])
            if res["locked"] as? Bool == true {
                if mode != "totp" || !auto || !prefer.isEmpty {
                    showAccounts(tab, origin, [], locked: keeper == "bitwarden" ? "Bitwarden" : "Vault", mode: mode, prefer: prefer)
                }
                return
            }
            let items = res["items"] as? [[String: Any]] ?? []
            let users = items
                .filter { mode != "totp" || ($0["has_totp"] as? Bool == true) }
                .map { ["user": $0["user"] as? String ?? "", "id": $0["id"] as? String ?? "", "host": $0["on"] as? String ?? ""] }
            showAccounts(tab, origin, users, locked: nil, mode: mode, prefer: prefer)
        case "fill":
            let user = m["user"] as? String ?? ""
            if !user.isEmpty && !curHost.isEmpty { lastUserByTab[ObjectIdentifier(tab)] = (curHost, user) }
            let items = Core.ask("vault_list", ["url": url])["items"] as? [[String: Any]] ?? []
            guard let id = picked(items, m, totp: false) else { return }
            let sec = Core.ask("vault_get", ["id": id, "url": url])
            guard let pass = sec["pass"] as? String else { return }
            fill(tab, origin, user: user, pass: pass)
        case "fill_totp":
            let items = Core.ask("vault_list", ["url": url])["items"] as? [[String: Any]] ?? []
            guard let id = picked(items, m, totp: true) else { return }
            guard let code = Core.ask("vault_get", ["id": id, "url": url])["totp"] as? String, !code.isEmpty else { return }
            run(tab, at: origin, "window.__searchFillTotp && window.__searchFillTotp(\(enc(code)))")
        case "unlock":
            Settings(app).open(over: app)
        case "vtype":
            let user = m["user"] as? String ?? ""
            if !user.isEmpty && !curHost.isEmpty { lastUserByTab[ObjectIdentifier(tab)] = (curHost, user) }
            let items = Core.ask("vault_list", ["url": url])["items"] as? [[String: Any]] ?? []
            guard let id = picked(items, m, totp: false),
                  let pass = Core.ask("vault_get", ["id": id, "url": url])["pass"] as? String else { return }
            typeOut(tab, origin, pass, user: user, mode: "pass")
        case "vtype_totp":
            let user = m["user"] as? String ?? ""
            let items = Core.ask("vault_list", ["url": url])["items"] as? [[String: Any]] ?? []
            guard let id = picked(items, m, totp: true),
                  let code = Core.ask("vault_get", ["id": id, "url": url])["totp"] as? String else { return }
            typeOut(tab, origin, code, user: user, mode: "totp")
        case "vtype_clip":
            guard let text = UIPasteboard.general.string, !text.isEmpty else { app.note(Core.word("Clipboard is empty")); return }
            typeOut(tab, origin, text, user: "", mode: "clipboard")
        case "vtype_ready":   // the page's field is ready, or there is none
            guard let t = typing, t.tab === tab, t.origin == origin, t.token == m["token"] as? String else { return }
            typing = nil
            guard m["ok"] as? Bool == true else { app.note(Core.word("Click a password or text field first")); return }
            guard app.page === tab.view else { return }
            let list = (try? JSONSerialization.data(withJSONObject: t.text.map(String.init))) ?? Data("[]".utf8)
            run(tab, at: origin, "for (const c of \(String(decoding: list, as: UTF8.self))) window.__searchVTypeChar(c)")
        default:
            break
        }
    }

    /// The login a row stands for; by its name where the row said no more.
    private func picked(_ items: [[String: Any]], _ m: [String: Any], totp: Bool) -> String? {
        let id = m["id"] as? String ?? "", user = m["user"] as? String ?? ""
        return items.first {
            if !id.isEmpty { return $0["id"] as? String == id }
            return ($0["user"] as? String == user || totp && user.isEmpty) && (!totp || $0["has_totp"] as? Bool == true)
        }?["id"] as? String
    }

    /// Whether this name and password are kept already for another address of the site, with none for this one.
    private func knownElsewhere(_ url: String, _ user: String, _ pass: String) -> Bool {
        let same = (Core.ask("vault_list", ["url": url])["items"] as? [[String: Any]] ?? []).filter { $0["user"] as? String == user }
        return !same.contains { ($0["on"] as? String ?? "").isEmpty }
            && same.contains { Core.ask("vault_get", ["id": $0["id"] ?? ""])["pass"] as? String == pass }
    }

    /// What waits for the page to say that its field is ready.
    private var typing: (tab: Tab, origin: String, token: String, text: [Unicode.Scalar])?

    /// Typed letter by letter, for fields that take no paste. As on the desktop: no control characters, and not over
    /// plain http unless the person allowed it.
    private func typeOut(_ tab: Tab, _ origin: String, _ text: String, user: String, mode: String) {
        let safe = origin.hasPrefix("https://") || ["localhost", "127.0.0.1", "[::1]"].contains(URL(string: origin)?.host ?? "")
        guard safe || app.prefs["vault_require_https"] as? Bool == false else {
            app.note(Core.word("Virtual typing is blocked on insecure http pages"))
            return
        }
        let letters = Array(text.unicodeScalars.filter { $0.properties.generalCategory != .control }.prefix(4096))
        guard !letters.isEmpty else { return }
        let token = UUID().uuidString
        typing = (tab, origin, token, letters)
        run(tab, at: origin, "window.__searchPrepareVType && window.__searchPrepareVType(\(enc(token)), \(enc(user)), \(enc(mode)))")
    }

    /// Runs a script only in a page of that site: another may have come since it asked.
    func run(_ tab: Tab, at origin: String, _ script: String, in world: WKContentWorld = Vault.world) {
        tab.view?.evaluateJavaScript("if (location.origin === \(enc(origin))) { \(script) }", in: nil, in: world)
    }

    private func enc(_ s: String) -> String {
        let d = (try? JSONSerialization.data(withJSONObject: [s])) ?? Data("[\"\"]".utf8)
        return String(decoding: d, as: UTF8.self).dropFirst().dropLast().description
    }

    private func showAccounts(_ tab: Tab, _ origin: String, _ users: [[String: String]], locked: String?, mode: String, prefer: String) {
        let uData = (try? JSONSerialization.data(withJSONObject: users)) ?? Data("[]".utf8)
        let uJson = String(decoding: uData, as: UTF8.self)
        let lJson = locked.map { "\"\($0)\"" } ?? "null"
        // The menu's own words, in the language chosen.
        let wData = (try? JSONSerialization.data(withJSONObject: Core.ask("menu_words"))) ?? Data("{}".utf8)
        let words = String(decoding: wData, as: UTF8.self)
        run(tab, at: origin, "window.__searchAccounts && window.__searchAccounts(\(uJson), \(lJson), \(enc(mode)), \(enc(prefer)), \(words))")
    }

    private func fill(_ tab: Tab, _ origin: String, user: String, pass: String) {
        run(tab, at: origin, "window.__searchFill && window.__searchFill(\(enc(user)), \(enc(pass)))")
    }

    func movedOn(_ tab: Tab) {
        guard let p = pending, p.tab === tab else { return }
        pending = nil
        let keeper = app.prefs["passwords"] as? String ?? "browser"
        guard keeper == "browser" || keeper == "bitwarden" else { return }
        let host = Core.ask("host", ["url": p.url])["text"] as? String ?? ""
        guard !host.isEmpty else { return }
        let who = p.user.isEmpty ? Core.word("this sign-in") : p.user
        let saving = app.prefs["password_saving"] as? String ?? "save"
        if keeper == "browser" && !ensureSelfOpen() { return }
        if knownElsewhere(p.url, p.user, p.pass) { return }
        if saving == "ask" {
            let alert = UIAlertController(
                title: Core.fill("Save the password for {who} on {site}?", ["who": who, "site": host]),
                message: nil,
                preferredStyle: .actionSheet
            )
            alert.addAction(UIAlertAction(title: Core.word("Save"), style: .default) { [weak self] _ in
                Core.later("vault_save", ["url": p.url, "name": host, "user": p.user, "pass": p.pass], { $0 }) { r in
                    if r["ok"] as? Bool == true { self?.app.note(Core.word("Saved to your vault")) }
                    else { self?.app.note(r["error"] as? String ?? "Could not save") }
                }
            })
            alert.addAction(UIAlertAction(title: Core.word("Cancel"), style: .cancel))
            app.present(alert, animated: true)
            return
        }
        Core.later("vault_save", ["url": p.url, "name": host, "user": p.user, "pass": p.pass], { $0 }) { [weak self] r in
            guard let self, r["ok"] as? Bool == true else { return }
            let savedId = r["id"] as? String ?? ""
            let prev = r["previous"] as? [String: Any]
            let msg = Core.fill("Saved the password for {who} on {site}", ["who": who, "site": host])
            self.app.note(msg)
            let alert = UIAlertController(title: msg, message: nil, preferredStyle: .actionSheet)
            alert.addAction(UIAlertAction(title: Core.word("Undo"), style: .destructive) { [weak self] _ in
                if let prev {
                    Core.later("vault_save", ["id": prev["id"] ?? "", "url": prev["url"] ?? p.url, "name": prev["name"] ?? "", "user": prev["user"] ?? "", "pass": prev["pass"] ?? "", "totp": prev["totp"] ?? "", "notes": prev["notes"] ?? ""], { $0 }) { _ in
                        self?.app.note(Core.fill("Put back the old password for {who} on {site}", ["who": who, "site": host]))
                    }
                } else {
                    Core.later("vault_delete", ["id": savedId], { $0 }) { _ in
                        self?.app.note(Core.fill("Removed the password for {who} on {site}", ["who": who, "site": host]))
                    }
                }
            })
            alert.addAction(UIAlertAction(title: Core.word("Keep"), style: .cancel))
            self.app.present(alert, animated: true)
        }
    }

    /// Kept off the person's other devices, and forgotten by iOS itself: also where the app is put away by then.
    func copySecret(_ secret: String, saying: String? = nil) {
        let secs = max(15, min(60, app.prefs["vault_clipboard_seconds"] as? Int ?? 30))
        UIPasteboard.general.setItems([[UTType.utf8PlainText.identifier: secret]],
                                      options: [.localOnly: true, .expirationDate: Date.now.addingTimeInterval(TimeInterval(secs))])
        app.note(saying ?? Core.fill("Copied. The clipboard forgets it in {n} seconds.", ["n": "\(secs)"]))
    }
}

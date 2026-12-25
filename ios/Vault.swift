import Foundation
import Security
import UIKit
import WebKit

/// Unified Self Password Manager & Direct Zero-Plugin Bitwarden/Vaultwarden controller for iOS.
/// All crypto, encryption, TLS, and sync live in `antarjala-core` (`core/src/vault.rs`, `core/src/bitwarden.rs`).
/// Device key wrapping uses the iOS Keychain (`kSecAttrAccessibleWhenUnlockedThisDeviceOnly`).
@MainActor
final class Vault {
    private unowned let app: Screen
    private let keychainAccount = "antarjala_vault_device_key"
    private let keychainService = "antarjala.vault"
    private var pending: (tab: Tab, url: String, user: String, pass: String)?
    private var lastUserByTab: [ObjectIdentifier: (host: String, user: String)] = [:]
    private var clearWork: DispatchWorkItem?
    var breaches: [String: Int] = [:]
    static let world = WKContentWorld.world(name: "searchForms")

    init(_ app: Screen) { self.app = app }

    private func loadDeviceKey() -> String? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: keychainAccount,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess,
              let data = item as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    func storeDeviceKey(_ b64: String) {
        let data = Data(b64.utf8)
        let match: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: keychainService,
            kSecAttrAccount as String: keychainAccount,
        ]
        SecItemDelete(match as CFDictionary)
        var add = match
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        SecItemAdd(add as CFDictionary, nil)
    }

    func ensureSelfOpen() -> Bool {
        let st = Core.ask("vault_status")
        if st["unlocked"] as? Bool == true { return true }
        if st["has_master"] as? Bool == true { return false }
        if let dk = loadDeviceKey(), Core.ask("vault_unlock", ["device_key": dk])["ok"] as? Bool == true {
            return true
        }
        var bytes = [UInt8](repeating: 0, count: 64)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else { return false }
        let b64 = Data(bytes).base64EncodedString()
        storeDeviceKey(b64)
        return Core.ask("vault_unlock", ["device_key": b64])["ok"] as? Bool == true
    }

    func onFormMessage(_ tab: Tab, body: Any) {
        let keeper = app.prefs["passwords"] as? String ?? "browser"
        guard keeper == "browser" || keeper == "bitwarden",
              let raw = body as? String,
              let m = (try? JSONSerialization.jsonObject(with: Data(raw.utf8))) as? [String: Any],
              let url = tab.url?.absoluteString,
              url.hasPrefix("https://") || url.hasPrefix("http://") else { return }
        let mode = (m["mode"] as? String) == "totp" ? "totp" : "pass"
        let auto = m["auto"] as? Bool ?? false
        let curHost = Core.ask("host", ["url": url])["text"] as? String ?? ""
        let prefer: String = {
            guard let prev = lastUserByTab[ObjectIdentifier(tab)], !prev.host.isEmpty, !curHost.isEmpty else { return "" }
            return (prev.host == curHost || curHost.hasSuffix(".\(prev.host)") || prev.host.hasSuffix(".\(curHost)")) ? prev.user : ""
        }()
        switch m["kind"] as? String {
        case "sent":
            if !tab.secret {
                let user = m["user"] as? String ?? ""
                if !user.isEmpty && !curHost.isEmpty { lastUserByTab[ObjectIdentifier(tab)] = (curHost, user) }
                pending = (tab, url, user, m["pass"] as? String ?? "")
            }
        case "focus":
            if keeper == "browser" { _ = ensureSelfOpen() }
            let res = Core.ask("vault_list", ["url": url])
            if res["locked"] as? Bool == true {
                if mode != "totp" || !auto || !prefer.isEmpty {
                    showAccounts(tab, [], locked: keeper == "bitwarden" ? "Bitwarden" : "Vault", mode: mode, prefer: prefer)
                }
                return
            }
            let items = res["items"] as? [[String: Any]] ?? []
            let users = items
                .filter { mode != "totp" || ($0["has_totp"] as? Bool == true) }
                .compactMap { $0["user"] as? String }
            showAccounts(tab, users, locked: nil, mode: mode, prefer: prefer)
        case "fill":
            let user = m["user"] as? String ?? ""
            if !user.isEmpty && !curHost.isEmpty { lastUserByTab[ObjectIdentifier(tab)] = (curHost, user) }
            let items = Core.ask("vault_list", ["url": url])["items"] as? [[String: Any]] ?? []
            guard let id = items.first(where: { $0["user"] as? String == user })?["id"] as? String else { return }
            let sec = Core.ask("vault_get", ["id": id, "url": url])
            guard let pass = sec["pass"] as? String, tab.url?.absoluteString == url else { return }
            fill(tab, user: user, pass: pass)
        case "fill_totp":
            let user = m["user"] as? String ?? ""
            let items = Core.ask("vault_list", ["url": url])["items"] as? [[String: Any]] ?? []
            guard let id = items.first(where: { ($0["has_totp"] as? Bool == true) && (($0["user"] as? String == user) || user.isEmpty) })?["id"] as? String else { return }
            let sec = Core.ask("vault_get", ["id": id, "url": url])
            guard let code = sec["totp"] as? String, !code.isEmpty, tab.url?.absoluteString == url else { return }
            fillTotp(tab, code: code)
        case "unlock":
            Settings(app).open(over: app)
        default:
            break
        }
    }

    private func enc(_ s: String) -> String {
        let d = (try? JSONSerialization.data(withJSONObject: [s])) ?? Data("[\"\"]".utf8)
        return String(decoding: d, as: UTF8.self).dropFirst().dropLast().description
    }

    private func showAccounts(_ tab: Tab, _ users: [String], locked: String?, mode: String, prefer: String) {
        let uData = (try? JSONSerialization.data(withJSONObject: users)) ?? Data("[]".utf8)
        let uJson = String(decoding: uData, as: UTF8.self)
        let lJson = locked.map { "\"\($0)\"" } ?? "null"
        tab.view?.evaluateJavaScript("window.__searchAccounts && window.__searchAccounts(\(uJson), \(lJson), \(enc(mode)), \(enc(prefer)))", in: nil, in: Self.world)
    }

    private func fill(_ tab: Tab, user: String, pass: String) {
        tab.view?.evaluateJavaScript("window.__searchFill && window.__searchFill(\(enc(user)), \(enc(pass)))", in: nil, in: Self.world)
    }

    private func fillTotp(_ tab: Tab, code: String) {
        tab.view?.evaluateJavaScript("window.__searchFillTotp && window.__searchFillTotp(\(enc(code)))", in: nil, in: Self.world)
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

    func copySecret(_ secret: String) {
        UIPasteboard.general.string = secret
        let secs = max(15, min(60, app.prefs["vault_clipboard_seconds"] as? Int ?? 30))
        app.note(Core.fill("Copied. The clipboard forgets it in {n} seconds.", ["n": "\(secs)"]))
        clearWork?.cancel()
        let work = DispatchWorkItem {
            if UIPasteboard.general.string == secret { UIPasteboard.general.string = "" }
        }
        clearWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(secs), execute: work)
    }
}

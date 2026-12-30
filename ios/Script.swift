#if SELFTEST
import CryptoKit
import UIKit

/// Plays tools/selftest/phone.test, as android's Script.kt does. The simulator lets nobody press its screen from
/// outside, so touches and keys go in through the calls the system makes: an XCUITest takes their place with the
/// full app. Pictures are asked of run-ios.sh. A check is asked again until it holds, or a minute is up.
@MainActor
final class Script {
    private static var running: Script?
    private let app: Screen
    private var steps: ArraySlice<String>
    private var passed = 0, failed = 0
    private var master = ""

    static func start(_ app: Screen) {
        guard let path = ProcessInfo.processInfo.environment["SCRIPT"], let text = try? String(contentsOfFile: path, encoding: .utf8) else { return }
        running = Script(app, text)
        Task { await running?.run() }
    }

    private init(_ app: Screen, _ text: String) {
        self.app = app
        steps = text.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty && !$0.hasPrefix("#") }[...]
    }

    private func say(_ line: String) {
        print(line)
        fflush(stdout)
    }

    private func rest(_ ms: Int) async { try? await Task.sleep(for: .milliseconds(ms)) }

    private func run() async {
        await rest(1000)
        while let step = steps.popFirst() {
            let cut = step.split(separator: " ", maxSplits: 1).map(String.init)
            let what = cut.count > 1 ? cut[1] : ""
            switch cut[0] {
            case "wait": await rest(Int(what) ?? 0)
            case "tap":
                switch what {
                case "field": app.field.becomeFirstResponder()
                case "reload": app.reload.sendActions(for: .touchUpInside)
                case "back": app.back.sendActions(for: .touchUpInside)
                case "tabs": app.count.sendActions(for: .touchUpInside)
                case "done": app.grid.done.sendActions(for: .touchUpInside)
                case "new": app.grid.plus.sendActions(for: .touchUpInside)
                case "regular": app.grid.regular.sendActions(for: .touchUpInside)
                case "menu": app.menu.sendActions(for: .touchUpInside)
                case "strip": app.strip.sendActions(for: .touchUpInside)
                case "private": app.grid.secretly.sendActions(for: .touchUpInside)
                default: app.stopEditing()
                }
                await rest(1000)
            case "type": app.field.insertText(what); await rest(300)
            case "press": _ = app.textFieldShouldReturn(app.field); await rest(300)
            case "mark": say("MARK \(what)"); await rest(4000)
            // A picture, and where everything on it is.
            case "shot": say("MARK \(what)"); await rest(1500); say(Measure.layout(what, presented)); await rest(2500)
            case "open", "close":   // the nth picture of the grid
                let mine = app.tabs.filter { $0.secret == app.grid.secret }
                if let n = Int(what), mine.indices.contains(n - 1) { cut[0] == "open" ? app.grid.onOpen(mine[n - 1]) : app.grid.onClose(mine[n - 1]) }
                await rest(1000)
            // `group new 1`, `group join 3 1`, `group paint 1 2`, `group name 1 Trip`…: tabs and groups by their place on the side shown.
            case "group":
                let w = what.split(separator: " ", maxSplits: 2).map(String.init)
                let mine = app.tabs.filter { $0.secret == app.grid.secret }, sets = app.groups.filter { $0.secret == app.grid.secret }
                func tab(_ i: Int) -> Tab? { w.count > i ? Int(w[i]).flatMap { mine[safe: $0 - 1] } : nil }
                func set(_ i: Int) -> TabGroup? { w.count > i ? Int(w[i]).flatMap { sets[safe: $0 - 1] } : nil }
                switch w.first ?? "" {
                case "new": if let t = tab(1) { app.group(.new(t, ask: false)) }
                case "join": if let t = tab(1), let g = set(2) { app.group(.join(t, g)) }
                case "leave": if let t = tab(1) { app.group(.leave(t)) }
                case "name": if let g = set(1) { app.group(.rename(g, w.count > 2 ? w[2] : "")) }
                case "paint": if let g = set(1) { app.group(.paint(g, w.count > 2 ? Int(w[2]) ?? 0 : 0)) }
                case "fold": if let g = set(1) { app.group(.fold(g)) }
                case "ungroup": if let g = set(1) { app.group(.ungroup(g)) }
                case "close": if let g = set(1) { app.group(.close(g)) }
                case "open": if let g = set(1) { app.group(.open(g)) }
                default: failed += 1; say("FAIL \(step) (no such group step)")
                }
                await rest(1000)
            // Downloads by name: one from a link, paused, gone on with.
            case "fetch": if let url = URL(string: what) { Downloads.shared.fetch(url) }; await rest(800)
            case "pause": Downloads.shared.pause(what); await rest(800)
            case "resume": Downloads.shared.resume(what); await rest(800)
            // The app put away (the phone locked, another app) and back, as iOS tells it.
            case "away": NotificationCenter.default.post(name: UIApplication.didEnterBackgroundNotification, object: nil); await rest(800)
            case "back": NotificationCenter.default.post(name: UIApplication.willEnterForegroundNotification, object: nil); await rest(800)
            // Words in the field of a list (bookmarks, history, downloads), as typed.
            case "find": if let shelf = front as? Shelf { shelf.field.text = what == "-" ? "" : what; shelf.field.sendActions(for: .editingChanged) }; await rest(500)
            // `vault address user password`: a sign-in put in the store. `form {…}`: what the sign-in script would say.
            case "vault":
                let w = what.split(separator: " ").map(String.init)
                _ = app.vault.ensureSelfOpen()
                if Core.ask("vault_save", ["url": w[0], "name": "", "user": w[1], "pass": w[2]])["ok"] as? Bool != true { failed += 1; say("FAIL \(step)") }
            // `login {…}`: one put in the store with all it has. `code-stays 3`: how long a two-factor code is shown.
            case "login":
                let one = (try? JSONSerialization.jsonObject(with: Data(what.utf8))) as? [String: Any] ?? [:]
                _ = app.vault.ensureSelfOpen()
                if Core.ask("vault_save", one)["ok"] as? Bool != true { failed += 1; say("FAIL \(step)") }
            case "write":   // over what is in the notes in front, \n for a new line
                func first(_ v: UIView) -> UITextView? { v as? UITextView ?? v.subviews.lazy.compactMap(first).first }
                if let text = first(front.view) { text.text = what.replacingOccurrences(of: "\\n", with: "\n") } else { failed += 1; say("FAIL \(step)") }
            case "code-stays": CodeLeft.stays = TimeInterval(what) ?? 120
            // The Keychain refusing, or without the vault's key, and as it was again.
            case "keys":
                switch what {
                case "refuse": app.vault.refuses = errSecInteractionNotAllowed
                case "answer": app.vault.refuses = nil
                case "lose": app.vault.lose()
                default: app.vault.find()
                }
            case "lock": _ = Core.ask("vault_lock")
            // `master now | next`: past the sheet, as one left open while the vault locked itself would.
            case "master":
                let two = what.components(separatedBy: " | ")
                app.vault.setMaster(two[0] == "-" ? "" : two[0], two[1] == "-" ? "" : two[1]) { self.master = $0 ?? "ok" }
                await rest(2500)
            case "form":
                app.page?.evaluateJavaScript("window.webkit.messageHandlers.searchForms.postMessage(\(String(reflecting: what)))", in: nil, in: Vault.world)
                await rest(700)
            case "copy": UIPasteboard.general.string = what == "-" ? "" : what
            case "focus":   // a field of the page by its id; the menu it brings is closed to scripts, so its roots are kept as they are made
                _ = try? await app.page?.evaluateJavaScript("""
                    if (!window.roots) { window.roots = []; const make = Element.prototype.attachShadow;
                      Element.prototype.attachShadow = function (o) { const r = make.call(this, o); roots.push(r); return r; }; }
                    document.activeElement.blur(); document.getElementById(\(String(reflecting: what))).focus(); 'ok'
                    """, in: nil, contentWorld: Vault.world)
                await rest(1000)
            case "page-menu":   // what the menu under a field says
                await check(step) {
                    let said = try? await self.app.page?.evaluateJavaScript("(window.roots || []).filter(r => r.host.isConnected).flatMap(r => [...r.querySelectorAll('.n, .lbl, .vk')]).map(e => e.textContent).join(' | ')", in: nil, contentWorld: Vault.world) as? String
                    return (said ?? "no answer", said == what)
                }
            case "take":   // the row of that menu that says so, as a press on it does
                await check(step) {
                    let said = try? await self.app.page?.evaluateJavaScript("(() => { const r = (window.roots || []).filter(r => r.host.isConnected).flatMap(r => [...r.querySelectorAll('.r')]).find(r => r.querySelector('.lbl').textContent === \(String(reflecting: what))); if (r) r.take(); return r ? 'taken' : 'no such row' })()", in: nil, contentWorld: Vault.world) as? String
                    return (said ?? "no answer", said == "taken")
                }
                await rest(700)
            case "measure": await Measure.run(what, app)
            case "many": Measure.many(Int(what) ?? 0, app)
            case "site": _ = Core.ask("add tile", ["text": what]); app.newTab.fill()
            // "web": until it is not opened again by itself; "once": one time.
            case "kill":
                for _ in 0..<(what == "once" ? 1 : 3) where !app.front.died {
                    app.page?.perform(Selector(("_killWebContentProcess")))
                    await rest(2500)
                }
            // What is pressed by its name, on whatever is in front: a row, a tile, a choice, the answer in a question.
            case "choose":
                if !choose(what) { failed += 1; say("FAIL \(step) (there is: \(controls().compactMap(\.accessibilityLabel).joined(separator: " | ")))") }
                await rest(1200)
            case "fill":   // the fields of a question, with | between
                for (field, text) in zip((front as? UIAlertController)?.textFields ?? (front as? Passkeys.Card).map { [$0.box] } ?? [], what.components(separatedBy: " | ")) { field.text = text }
            case "look": (front as? Shelf).map { $0.field.text = what; $0.fill() }; await rest(500)
            case "entry": (front as? Shelf)?.open(Int(what) ?? 1); await rest(1200)
            case "remove": (front as? Shelf)?.remove(Int(what) ?? 1); await rest(800)
            // Tap the nth row of a list, as a finger would.
            case "row": if let shelf = front as? Shelf, let n = Int(what), shelf.list.numberOfSections > 0, n <= shelf.list.numberOfRows(inSection: 0) {
                shelf.tableView(shelf.list, didSelectRowAt: IndexPath(row: n - 1, section: 0)) }; await rest(800)
            case "offer": if let n = Int(what), app.offers.rows.indices.contains(n - 1) { app.offers.rows[n - 1].sendActions(for: .touchUpInside) }; await rest(1000)
            case "letters": for one in what { app.field.insertText(String(one)); await rest(150) }
            case "scroll":   // as a finger would, so many points, up with a minus
                guard let by = Int(what), let scroll = app.page?.scrollView else { break }
                let end = scroll.contentSize.height - scroll.bounds.height
                for _ in 0..<10 {
                    scroll.contentOffset.y = min(max(0, scroll.contentOffset.y + CGFloat(by) / 10), max(0, end))
                    app.moved(to: scroll.contentOffset.y, of: end)
                    await rest(16)
                }
                await rest(500)
            case "set": let two = what.split(separator: " ", maxSplits: 1).map(String.init); app.set(two[0], two[1] == "on" ? true : two[1] == "off" ? false : two[1] as Any); await rest(500)
            case "picture": Settings(app).hang(UIGraphicsImageRenderer(size: CGSize(width: 900, height: 1600)).jpegData(withCompressionQuality: 0.8) { at in
                for i in 0..<40 { UIColor(hue: 0.55 + CGFloat(i) / 200, saturation: 0.5, brightness: what == "dark" ? 0.3 : 0.95, alpha: 1).setFill(); at.fill(CGRect(x: 0, y: i * 40, width: 900, height: 40)) }
            }); await rest(500)
            case "end":   // the screen in front scrolled to its end
                func first(_ v: UIView) -> UIScrollView? { (v as? UIScrollView).flatMap { $0 is UITextView ? nil : $0 } ?? v.subviews.lazy.compactMap(first).first }
                if let scroll = first(front.view) { scroll.setContentOffset(CGPoint(x: 0, y: max(-scroll.adjustedContentInset.top, scroll.contentSize.height - scroll.bounds.height + scroll.adjustedContentInset.bottom)), animated: false) }
                await rest(500)
            case "speak": Speech.choose(what == "-" ? nil : what); app.speak(); Settings.shown?.reopen(); await rest(600); await rest(500)
            case "past": Measure.past(Int(what) ?? 0)
            case "shield": app.shield(what == "on"); await rest(1000)
            case "js":
                let parts = what.components(separatedBy: " => ")
                await check(step) {
                    let said = try? await self.app.page?.evaluateJavaScript("String(\(parts[0]))") as? String
                    return (said ?? "no answer", (said ?? "").contains(parts[1]))
                }
            case "expect":
                let pair = what.split(separator: " ", maxSplits: 1).map(String.init)
                let want = pair.count > 1 ? pair[1] : ""
                await check(step) {
                    let has = self.state(pair[0], want)
                    return (has, ["url", "passkey-has"].contains(pair[0]) ? has.contains(want) : has == want)
                }
            default: failed += 1; say("FAIL \(step) (no such step)")
            }
        }
        say("DONE \(passed) passed, \(failed) failed")
    }

    private var presented: UIView {
        var at: UIViewController = app
        while let over = at.presentedViewController, !over.isBeingDismissed { at = over }
        return at.view
    }

    private var front: UIViewController {
        var at: UIViewController = app
        while let over = at.presentedViewController, !over.isBeingDismissed { at = over }
        return (at as? UINavigationController)?.topViewController ?? at
    }

    private func controls() -> [UIControl] {
        func under(_ view: UIView) -> [UIControl] { view.subviews.flatMap { one in one.isHidden ? [] : ((one as? UIControl).map { [$0] } ?? []) + under(one) } }
        return under(front.view)
    }

    private func labels(_ view: UIView) -> [UILabel] { view.subviews.flatMap { one in one.isHidden ? [] : ((one as? UILabel).map { [$0] } ?? []) + labels(one) } }

    private func choose(_ name: String) -> Bool {
        let word = Core.word(name)
        if let box = front as? UIAlertController, let action = box.actions.first(where: { $0.title == word }) {
            typealias Act = @convention(block) (UIAlertAction) -> Void
            let act = action.value(forKey: "handler").map { unsafeBitCast($0 as AnyObject, to: Act.self) }
            box.presentingViewController?.dismiss(animated: false) { act?(action) }
            return true
        }
        let all = controls().filter(\.isEnabled)
        if let one = all.first(where: { $0.accessibilityLabel == word || ($0 as? Row)?.title == word || ($0 as? UIButton)?.currentTitle == word || ($0 as? UIButton)?.configuration?.title == word }) {
            one.sendActions(for: .touchUpInside)
            return true
        }
        return false
    }

    private func state(_ what: String, _ want: String) -> String {
        switch what {
        case "url": return app.url?.absoluteString ?? ""
        case "bar": return app.field.text ?? ""
        // The simulator keeps the keyboard away while the Mac's own is connected to it, so the focus has to speak for it.
        case "editing", "keyboard": return app.field.isFirstResponder ? "on" : "off"
        case "selected": return app.field.selectedTextRange.flatMap { app.field.text(in: $0) } ?? ""
        case "heard": return app.heard.joined(separator: ",")
        case "reload": return app.reload.isHidden ? "off" : "on"
        case "grid": return app.grid.isHidden ? "off" : "on"
        case "secret": return app.front.secret ? "on" : "off"
        case "tabs": return "\(app.tabs.filter { !$0.secret }.count),\(app.tabs.filter(\.secret).count)"
        case "count": return app.count.accessibilityValue ?? ""
        case "tiles": return app.newTab.names
        case "place": return Measure.place(app)
        case "live": return "\(app.tabs.filter { $0.view != nil }.count)"
        case "title": return app.front.name
        // The names kept for a site, in order.
        case "kept":
            let host = want.split(separator: " ").first.map(String.init) ?? ""
            let items = Core.ask("vault_list", ["url": "http://\(host):8765/"])["items"] as? [[String: Any]] ?? []
            return (host + " " + items.compactMap { $0["user"] as? String }.sorted().joined(separator: ",")).trimmingCharacters(in: .whitespaces)
        // `expect login ann notes …`: what is kept for the login of that user name.
        case "login":
            let w = want.split(separator: " ", maxSplits: 2).map(String.init)
            let all = Core.ask("vault_search", ["text": ""])["items"] as? [[String: Any]] ?? []
            guard w.count > 1, let id = all.first(where: { $0["user"] as? String == w[0] })?["id"] as? String else { return "no such login" }
            return "\(w[0]) \(w[1]) \((Core.ask("vault_entry", ["id": id])[w[1]] as? String ?? "").replacingOccurrences(of: "\n", with: "\\n"))".trimmingCharacters(in: .whitespaces)
        // Words on the screen in front, in a label of their own.
        case "shows": return labels(front.view).contains { $0.text == want } ? want : labels(front.view).compactMap(\.text).joined(separator: " | ")
        case "shows-not": return state("shows", want) == want ? "there" : want
        case "clipboard": return UIPasteboard.general.string ?? ""
        case "clipboard-code": return UIPasteboard.general.string?.range(of: "^[0-9]{6}$", options: .regularExpression) != nil ? "yes" : "no"
        // The two-factor code shown: as the store has it, in its last seconds, or no longer.
        case "code":
            guard let label = labels(front.view).compactMap({ $0 as? CodeLeft }).first else { return "none" }
            let said = label.text ?? ""
            if said.hasPrefix("•") { return "hidden" }
            guard said.range(of: "^\u{2066}[0-9]{3} [0-9]{3}\u{2069}   [0-9]+ s$", options: .regularExpression) != nil else { return said }
            return want == "late" ? (label.late ? "late" : "live") : "live"
        case "saved": return (Core.ask("tabs")["tabs"] as? [[String: Any]] ?? []).compactMap { ($0["url"] as? String).flatMap(URL.init)?.fragment ?? "-" }.joined(separator: ",")
        case "screen": return (front as? Page)?.heading.text ?? (front is Menu ? "menu" : front === app ? "page" : "\(type(of: front))")
        case "entries": return (front as? Shelf)?.names.joined(separator: ",") ?? "no list"
        case "on": return controls().compactMap { $0 as? Row }.filter { $0.toggle?.on == true || $0.accessibilityTraits.contains(.selected) }.map(\.title).joined(separator: ",")
        case "offers": return app.offers.isHidden ? "off" : app.offers.rows.map(\.title).joined(separator: ",")
        case "small": return app.small ? "on" : "off"
        case "note": return Note.said
        case "pressable": return controls().contains { $0.isEnabled && ($0.accessibilityLabel == Core.word(want) || ($0 as? Row)?.title == Core.word(want)) } ? want : "not there"
        case "pressable-not": return state("pressable", want) == want ? "there" : want
        case "passkey", "passkey-has": return (front as? Passkeys.Card).map { "\($0.asks) \($0.box.isHidden ? "" : "[password] ")\($0.says)".trimmingCharacters(in: .whitespaces) } ?? "no card"
        case "keychain": return app.vault.passkeyKey == nil ? "empty" : "key"
        case "vault": return app.vault.ensureSelfOpen() ? "open" : "closed"
        case "vault-key": return app.vault.hasKey ? "kept" : "none"
        case "vault-file": return Core.ask("vault_status")["has_file"] as? Bool == true ? "there" : "none"
        case "has-master": return Core.ask("vault_status")["has_master"] as? Bool == true ? "yes" : "no"
        case "master": return master
        case "room": return Measure.room(front, app)
        case "back": return app.back.isEnabled ? "on" : "off"
        case "shield": return app.filter == nil ? "none" : "ready"
        case "core": return Core.word(want)
        // `expect pref wall colour`: what is kept for the setting named first.
        case "pref":
            let name = want.split(separator: " ").first.map(String.init) ?? ""
            let value = app.prefs[name].map { v -> String in
                if let n = v as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() { return n.boolValue ? "true" : "false" }
                return "\(v)"
            } ?? "-"
            return "\(name) \(value)"
        case "page": return app.card.layer.cornerRadius > 0 && app.card.line == nil ? "card" : app.card.layer.cornerRadius == 0 && app.card.line == 0 ? "edge" : "between"
        case "wall": let has = app.newTab.wearing; return has.hasPrefix(want) ? want : has
        // The groups of the side shown: name, colour and how many tabs, ":folded" when folded.
        case "groups":
            return app.groups.filter { $0.secret == app.grid.secret }.map { g in
                "\(g.name):\(TabGroup.colours[g.colour].1):\(app.tabs.filter { $0.group == g.id && $0.secret == g.secret }.count)" + (g.folded ? ":folded" : "")
            }.joined(separator: ",")
        case "saved-groups": return (Core.ask("tabs")["groups"] as? [[String: Any]] ?? []).map { "\($0["name"] ?? ""):\($0["colour"] ?? "")" }.joined(separator: ",")
        case "sections": return app.grid.shape
        case "fresh": return app.grid.fresh.superview?.isHidden == false && app.grid.fresh.window != nil ? "on" : "off"
        case "backdrop": let has = app.grid.backdrop.isHidden ? "off" : app.grid.backdrop.wearing; return has.hasPrefix(want) ? want : has
        // Easier reading: the app's text size as the window has it, and how much larger the page is drawn.
        case "textsize": return (app.view.window ?? UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first)?.traitCollection.preferredContentSizeCategory.rawValue ?? "none"
        case "zoom": return String(format: "%.2f", Ease.zoom)
        case "animations": return UIView.areAnimationsEnabled ? "on" : "off"
        // A download: its name and how it stands, going, paused, stopped, done or gone.
        case "load":
            let name = want.split(separator: " ").dropLast().joined(separator: " ")   // a name may have spaces
            let f = (Core.ask("downloads")["files"] as? [[String: Any]] ?? []).first { $0["path"] as? String == name }
            guard let f else { return "\(name) none" }
            let state = Downloads.shared.state(name, done: f["done"] as? Bool ?? false, url: f["url"] as? String ?? "", size: (f["size"] as? NSNumber)?.int64Value ?? 0, paused: f["paused"] as? Bool ?? false)
            let word: String
            switch state {
            case .going: word = "going"
            case .paused: word = "paused"
            case .stopped: word = "stopped"
            case .done: word = "done"
            case .gone: word = "gone"
            }
            return "\(name) \(word)"
        // How much of a download's file is here, in whole kilobytes, and its fingerprint once whole.
        case "here":
            let name = want.split(separator: " ").dropLast().joined(separator: " ")   // a name may have spaces
            let size = (try? FileManager.default.attributesOfItem(atPath: Downloads.folder.appendingPathComponent(name).path)[.size] as? Int64) ?? nil
            return name + " " + (size.map { "\($0 / 1024)" } ?? "none")
        case "sha":
            let name = want.split(separator: " ").dropLast().joined(separator: " ")   // a name may have spaces
            guard let data = try? Data(contentsOf: Downloads.folder.appendingPathComponent(name)) else { return "\(name) none" }
            return name + " " + SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
        // The line above the downloads, from its start: the speed after it changes from moment to moment.
        // The newest of what could not be finished, from its start.
        case "told": let has = Downloads.shared.told.first ?? ""; return !want.isEmpty && has.hasPrefix(want) ? want : has
        case "summary": let has = (front as? Shelf)?.sumText ?? "no list"; return !want.isEmpty && has.hasPrefix(want) ? want : has
        case "style": return [.dark: "dark", .light: "light"][app.overrideUserInterfaceStyle] ?? "system"
        default: return "no such check"
        }
    }

    private func check(_ step: String, _ ask: () async -> (String, Bool)) async {
        let until = Date.now.addingTimeInterval(60)
        while true {
            let (has, holds) = await ask()
            if holds { passed += 1; return say("PASS \(step)") }
            if Date.now > until { failed += 1; return say("FAIL \(step) (it is: \(has))") }
            await rest(250)
        }
    }
}
#endif

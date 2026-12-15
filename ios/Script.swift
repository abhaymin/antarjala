#if SELFTEST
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
                case "private": app.grid.secretly.sendActions(for: .touchUpInside)
                default: app.stopEditing()
                }
                await rest(1000)
            case "type": app.field.insertText(what); await rest(300)
            case "press": _ = app.textFieldShouldReturn(app.field); await rest(300)
            case "mark": say("MARK \(what)"); await rest(4000)
            case "open", "close":   // the nth picture of the grid
                let mine = app.tabs.filter { $0.secret == app.grid.secret }
                if let n = Int(what), mine.indices.contains(n - 1) { cut[0] == "open" ? app.grid.onOpen(mine[n - 1]) : app.grid.onClose(mine[n - 1]) }
                await rest(1000)
            case "measure": await Measure.run(what, app)
            case "many": Measure.many(Int(what) ?? 0, app)
            case "site": _ = Core.ask("add tile", ["text": what]); app.newTab.fill()
            case "kill": app.page?.perform(Selector(("_killWebContentProcess"))); await rest(1000)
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
                    return (has, pair[0] == "url" ? has.contains(want) : has == want)
                }
            default: failed += 1; say("FAIL \(step) (no such step)")
            }
        }
        say("DONE \(passed) passed, \(failed) failed")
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
        case "saved": return (Core.ask("tabs")["tabs"] as? [[String: Any]] ?? []).compactMap { ($0["url"] as? String).flatMap(URL.init)?.fragment ?? "-" }.joined(separator: ",")
        case "back": return app.back.isEnabled ? "on" : "off"
        case "shield": return app.filter == nil ? "none" : "ready"
        case "core": return Core.word(want)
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

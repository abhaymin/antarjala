#if SELFTEST
import UIKit

/// For the tests: whether the buttons are where they belong, and how long things take. Not in the app people get.
@MainActor
enum Measure {
    private static var bar: [String: CGRect] = [:]   // where each was first seen, for a width of the screen

    /// "ok", or what is out of its place: too small for a finger, over another, off the bar's line or its margins,
    /// or not where it was on the screen before.
    static func place(_ app: Screen) -> String {
        guard let root = app.view, let window = root.window else { return "no window" }
        window.layoutIfNeeded()
        let safe = root.bounds.inset(by: root.safeAreaInsets), right = root.effectiveUserInterfaceLayoutDirection == .rightToLeft
        let up = !app.grid.isHidden, editing = app.field.isFirstResponder
        let shown: [(String, UIView)] = up ? [("new", app.grid.plus), ("tabs", app.grid.regular), ("private", app.grid.secretly), ("done", app.grid.done)]
            : editing ? [("address", app.field)] : [("back", app.back), ("address", app.field), ("count", app.count)]
        if !up, !editing {   // the menu's button is in the address field, at its beginning
            let menu = app.menu.convert(app.menu.bounds, to: root), field = app.field.convert(app.field.bounds, to: root)
            if menu.width < 43.9 || menu.height < 43.9 || abs((right ? field.maxX - menu.maxX : menu.minX - field.minX)) > 0.6 || abs(menu.midY - field.midY) > 0.6 { return "the menu is out of its place: \(menu) in \(field)" }
        }
        let at = shown.map { ($0.0, $0.1.convert($0.1.bounds, to: root)) }
        var bad: [String] = []
        for (i, (name, f)) in at.enumerated() {
            if f.width < 43.9 || f.height < 43.9 { bad.append("\(name) is \(Int(f.width)) by \(Int(f.height))") }
            if f.minX < safe.minX + 7.9 || f.maxX > safe.maxX - 7.9 { bad.append("\(name) is too near the side") }
            if !editing, abs(f.midY - (app.onTop ? safe.minY + Look.bar / 2 : safe.maxY - Look.bar / 2)) > 0.6 { bad.append("\(name) is off the line") }
            for (other, g) in at[(i + 1)...] where f.insetBy(dx: 0.1, dy: 0.1).intersects(g) { bad.append("\(name) is over \(other)") }
            if (f.midX - safe.midX) * (right ? -1 : 1) > 0, ["back", "new"].contains(name) { bad.append("\(name) is on the wrong side") }
            if (f.midX - safe.midX) * (right ? -1 : 1) < 0, ["count", "done"].contains(name) { bad.append("\(name) is on the wrong side") }
            let key = "\(name) \(editing) \(app.onTop) \(right) \(Int(root.bounds.width))"
            if let was = bar[key], abs(was.minX - f.minX) + abs(was.minY - f.minY) + abs(was.width - f.width) > 1 { bad.append("\(name) moved from \(was) to \(f)") }
            bar[key] = bar[key] ?? f
        }
        if let back = bar["back false \(app.onTop) \(right) \(Int(root.bounds.width))"], let new = bar["new false \(app.onTop) \(right) \(Int(root.bounds.width))"], back != new { bad.append("New tab is not where Back was") }
        print("PLACE \(at.map { "\($0.0) \(Int($0.1.minX)),\(Int($0.1.minY)) \(Int($0.1.width))x\(Int($0.1.height))" }.joined(separator: " | "))")
        return bad.isEmpty ? "ok" : bad.joined(separator: "; ")
    }

    /// "ok", or the presses on the screen in front that are too small for a finger or past its side, and words cut short.
    static func room(_ front: UIViewController, _ app: Screen) -> String {
        guard let root = front.view, let window = root.window else { return "no window" }
        window.layoutIfNeeded()
        var bad: [String] = []
        func look(_ view: UIView) {
            guard !view.isHidden, view.alpha > 0 else { return }
            let f = view.convert(view.bounds, to: root)
            if let one = view as? UIControl, !(view is UITextField), f.height > 0 {
                let name = one.accessibilityLabel ?? (one as? UIButton)?.currentTitle ?? "?"
                if f.width < 43.9 || f.height < 43.9 { bad.append("\(name) is \(Int(f.width)) by \(Int(f.height))") }
                if f.minX < -0.1 || f.maxX > root.bounds.width + 0.1 { bad.append("\(name) is past the side") }
            }
            if let text = view as? UILabel, let said = text.text, !said.isEmpty, text.numberOfLines == 0 {
                let need = text.sizeThatFits(CGSize(width: f.width, height: .greatestFiniteMagnitude)).height
                if need > f.height + 1 { bad.append("“\(said)” is cut") }
            }
            view.subviews.forEach(look)
        }
        look(root)
        return bad.isEmpty ? "ok" : bad.joined(separator: "; ")
    }

    /// Every leaf that shows, in points on the screen: what it is, its words, where.
    static func layout(_ name: String, _ root: UIView) -> String {
        guard let window = root.window else { return "LAYOUT \(name) no window" }
        window.layoutIfNeeded()
        var out: [String] = []
        func look(_ view: UIView, _ clip: CGRect) {
            guard !view.isHidden, view.alpha > 0.01 else { return }
            let f = view.convert(view.bounds, to: window)
            let inside = view.clipsToBounds ? clip.intersection(f) : clip
            guard f.intersects(clip) || !view.clipsToBounds else { return }
            let kind: String? = view is UILabel ? "text" : view is UIImageView ? "image" : view is UITextField ? "field" : view is Switch ? "switch" : nil
            let words = (view as? UILabel)?.text ?? (view as? UITextField).map { $0.text?.isEmpty == false ? $0.text! : $0.placeholder ?? "" } ?? view.accessibilityLabel ?? ""
            if let kind, f.width > 0, f.height > 0, f.intersects(window.bounds) {
                out.append(String(format: "%@ %.2f %.2f %.2f %.2f %@", kind, f.minX, f.minY, f.width, f.height, words.replacingOccurrences(of: "\n", with: " ")))
            }
            if view.layer.cornerRadius > 0 || view.layer.borderWidth > 0, f.width > 30, !(view is UILabel) {
                out.append(String(format: "box %.2f %.2f %.2f %.2f r%.1f %@", f.minX, f.minY, f.width, f.height, view.layer.cornerRadius, String(describing: type(of: view))))
            }
            if view is UILabel || view is UITextField || view is Switch { return }
            view.subviews.forEach { look($0, inside) }
        }
        look(window, window.bounds)
        // Anything drawn larger or smaller than itself is drawn between pixels.
        var up: UIView? = root
        while let v = up {
            if !v.transform.isIdentity || !CATransform3DIsIdentity(v.layer.transform) { out.append("scaled \(type(of: v)) \(v.transform) \(v.layer.transform.m11)") }
            up = v.superview
        }
        return "LAYOUT \(name)\n" + out.joined(separator: "\n") + "\nEND"
    }

    /// So many pages in the history, over the last months.
    static func past(_ n: Int) {
        for i in 0..<n { _ = Core.ask("visit", ["url": "https://site\(i % 400).example/page/\(i)", "title": "Page \(i) about tea and bread"]) }
    }

    private static func now() -> Double { CACurrentMediaTime() * 1000 }

    /// Since the system began the process.
    static func age() -> Int {
        var info = kinfo_proc(), size = MemoryLayout<kinfo_proc>.stride, id = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        sysctl(&id, 4, &info, &size, nil, 0)
        let t = info.kp_proc.p_un.__p_starttime
        return Int((Date().timeIntervalSince1970 - Double(t.tv_sec) - Double(t.tv_usec) / 1e6) * 1000)
    }

    static func memory() -> Int {
        var info = task_vm_info_data_t(), n = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        _ = withUnsafeMutablePointer(to: &info) { $0.withMemoryRebound(to: integer_t.self, capacity: Int(n)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &n) } }
        return Int(info.phys_footprint / 1_048_576)
    }

    /// The work the app does before the next picture can be shown: over 8 ms, a 120 Hz screen misses one.
    private static func work(_ name: String, _ times: Int, _ rest: Int, _ what: (Int) -> Void) async {
        var took: [Double] = []
        for i in 0..<times {
            let from = now()
            what(i)
            CATransaction.flush()
            took.append(now() - from)
            try? await Task.sleep(for: .milliseconds(rest))
        }
        took.sort()
        print(String(format: "TIME %@: middle %.1f ms, worst %.1f ms, of %d", name, took[took.count / 2], took.last!, times))
    }

    static func run(_ what: String, _ app: Screen) async {
        switch what {
        case "switch":
            let live = app.tabs.filter { $0.view != nil }
            await work("switch between \(live.count) live pages", 20, 400) { app.bring(live[$0 % live.count]) }
        case "grid":
            await work("open the grid, \(app.tabs.count) tabs", 10, 500) { i in app.showGrid(i % 2 == 0) }
        case "save":
            await work("save \(app.tabs.count) tabs", 20, 20) { i in app.tabs[0].title = "T\(i)"; app.keep() }
        case "new":
            await work("new tab", 10, 400) { i in i % 2 == 0 ? app.open(secret: false) : app.close(app.front) }
        case "suggest":
            var took: [Double] = []
            for text in ["s", "si", "site", "site1", "tea", "bread", "page 9", "zzz"] {
                let from = now()
                let said: [String: Any] = await withCheckedContinuation { go in Core.later("suggest", ["text": text, "tabs": []]) { $0 } then: { go.resume(returning: $0) } }
                took.append(now() - from)
                _ = said
            }
            print(String(format: "TIME suggestions: middle %.1f ms, worst %.1f ms (beside the screen's work)", took.sorted()[4], took.max()!))
        case "history":
            let from = now()
            let shelf = Shelf(app, .history)
            app.present(Book(rootViewController: shelf), animated: false)
            CATransaction.flush()
            let first = now() - from
            while shelf.names.isEmpty, now() - from < 20_000 { try? await Task.sleep(for: .milliseconds(5)) }
            print(String(format: "TIME open the history: screen %.1f ms, %d entries there after %.0f ms", first, shelf.names.count, now() - from))
            app.dismiss(animated: false)
        case "menu":
            await work("open and close the menu", 10, 700) { i in i % 2 == 0 ? app.showMenu() : app.dismiss(animated: true) }
        case "scroll":
            let list = app.grid.list!, meter = Meter(list)
            let (frames, late, worst) = await meter.run()
            print(String(format: "TIME scroll the grid, %d tabs: %d pictures, %d late, worst %.0f ms", app.tabs.count, frames, late, worst))
        default: print("MEMORY \(memory()) MB, \(app.tabs.count) tabs, \(app.tabs.filter { $0.view != nil }.count) live; \(age()) ms since the start")
        }
        fflush(stdout)
    }

    /// Moves the grid from end to end as a quick finger would, and counts the pictures that came late.
    private final class Meter {
        let list: UICollectionView
        var link: CADisplayLink?, last = 0.0, frames = 0, late = 0, worst = 0.0, way: CGFloat = 1, turns = 0
        var done: CheckedContinuation<Void, Never>?
        init(_ list: UICollectionView) { self.list = list }
        func run() async -> (Int, Int, Double) {
            await withCheckedContinuation { done = $0; link = CADisplayLink(target: self, selector: #selector(step)); link!.add(to: .main, forMode: .common) }
            return (frames, late, worst)
        }
        @objc func step(_ link: CADisplayLink) {
            if last > 0 {
                let gap = (link.timestamp - last) * 1000
                frames += 1
                if gap > link.duration * 1500 { late += 1 }
                worst = max(worst, gap)
            }
            last = link.timestamp
            let end = max(0, list.contentSize.height - list.bounds.height), y = list.contentOffset.y + way * 50
            list.contentOffset.y = min(max(0, y), end)
            if y <= 0 || y >= end { way = -way; turns += 1 }
            if turns >= 4 { link.invalidate(); done?.resume(); done = nil }
        }
    }

    /// Tabs as they are after a start: an address, a title and a picture on disk, no page.
    static func many(_ n: Int, _ app: Screen) {
        let picture = UIGraphicsImageRenderer(size: CGSize(width: 200, height: 360)).image { at in
            for i in 0..<12 { UIColor(hue: CGFloat(i) / 24, saturation: 0.3, brightness: 0.9, alpha: 1).setFill(); at.fill(CGRect(x: 8, y: i * 30, width: 184, height: 24)) }
        }
        app.add((0..<n).map { i in
            let tab = Tab(kept: ["url": "http://127.0.0.1:8765/phone.html?\(i)", "title": "Page number \(i)"])
            tab.picture = picture
            return tab
        })
    }
}
#endif

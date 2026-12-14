import CryptoKit
import UIKit
import WebKit

/// The Rust core, which every Antarjāla shares: core/src/phone.rs lists what it answers.
enum Core {
    static func ask(_ op: String, _ with: [String: Any] = [:]) -> [String: Any] {
        var request = with
        request["op"] = op
        guard let data = try? JSONSerialization.data(withJSONObject: request),
              let said = antarjala_call(String(decoding: data, as: UTF8.self)) else { return [:] }
        defer { antarjala_free(said) }
        let answer = try? JSONSerialization.jsonObject(with: Data(String(cString: said).utf8))
        return answer as? [String: Any] ?? [:]
    }

    /// A label in the language in use.
    static func word(_ en: String) -> String { ask("word", ["text": en])["text"] as? String ?? en }
}

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let scene = UISceneConfiguration(name: nil, sessionRole: session.role)
        scene.delegateClass = SceneDelegate.self
        return scene
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = Screen()
        window.makeKeyAndVisible()
        self.window = window
    }

    private var screen: Screen? { window?.rootViewController as? Screen }
    func sceneWillResignActive(_ scene: UIScene) { screen?.keep() }
    func sceneDidEnterBackground(_ scene: UIScene) { screen?.veil(true) }
    func sceneWillEnterForeground(_ scene: UIScene) { screen?.veil(false) }
}

/// The browser: the page in front, and the bar below it: Back, the site's name or, once tapped, its address, and
/// the count of tabs, which opens them all. The bar is the same as android/app/src/main/java/antarjala/phone/MainActivity.kt.
final class Screen: UIViewController, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler, UITextFieldDelegate, UIGestureRecognizerDelegate {
    private(set) var tabs: [Tab] = []
    private(set) var front: Tab!
    var page: WKWebView? { front.view }
    var url: URL? { front.url }
    let field = UITextField()
    let back = UIButton(type: .system), count = UIButton(type: .system), reload = UIButton(type: .system)
    private(set) lazy var grid = Grid()   // both are made once the core has the language and the bookmarks
    private(set) lazy var newTab = NewTab()
    private let bar = UIView(), under = UIView(), mark = UILabel()
    private let card = Card(line: Look.line)
    private let said = UILabel()
    private let room = UIScrollView()   // it scrolls for the largest text on a phone held sideways
    private let progress = UIProgressView(progressViewStyle: .bar)
    private let cover = UIView()
    private var resting: NSLayoutConstraint!, lifted: NSLayoutConstraint!
    private var beside: [NSLayoutConstraint] = [], alone: [NSLayoutConstraint] = []   // the address, with its neighbours and without
    private(set) var heard: [String] = []
    private(set) var filter: WKContentRuleList?
    private var settled = false
    private var clock = 0
    private var due = false, written = Data()
    private let scripts = WKUserContentController()
    private var apart: WKWebsiteDataStore?   // the private tabs', in memory, for as long as there is one

    /// Pages kept live: the one in front and the two used before it.
    static let live = 3

    override func viewDidLoad() {
        super.viewDidLoad()
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("antarjala")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        _ = Core.ask("open", ["dir": dir.path, "lang": Locale.preferredLanguages.first ?? "en"])

        let words = Core.ask("page")
        scripts.add(self, name: "proof")
        for (name, topOnly) in [("bridge", false), ("page", true)] {
            scripts.addUserScript(WKUserScript(source: words[name] as? String ?? "", injectionTime: .atDocumentStart, forMainFrameOnly: topOnly))
        }

        let last = Core.ask("tabs")
        tabs = (last["tabs"] as? [[String: Any]] ?? []).map { Tab(kept: $0) }
        if tabs.isEmpty { tabs = [Tab()] }
        front = tabs[min(max(0, last["active"] as? Int ?? 0), tabs.count - 1)]
        touch(front)
        build()
        Tab.tidy(tabs)
        bring(front)

        // A page waits for the ad blocker; one that could not be made is said so, and pages load without it.
        // WebKit keeps the one it made, so it is made again only when the rules have changed.
        let rules = words["shield"] as? String ?? ""
        let id = "shield-" + SHA256.hash(data: Data(rules.utf8)).prefix(8).map { String(format: "%02x", $0) }.joined()
        guard let store = WKContentRuleListStore.default() else { return settle(nil) }
        store.lookUpContentRuleList(forIdentifier: id) { [weak self] kept, _ in
            if let kept { self?.settle(kept); return }
            store.compileContentRuleList(forIdentifier: id, encodedContentRuleList: rules) { made, why in
                if made == nil { NSLog("No ad blocking: %@", "\(String(describing: why))") }
                self?.settle(made)
                store.getAvailableContentRuleListIdentifiers { all in
                    for old in all ?? [] where old != id { store.removeContentRuleList(forIdentifier: old) { _ in } }
                }
            }
        }
        #if SELFTEST
        Script.start(self)
        #endif
    }

    private func settle(_ made: WKContentRuleList?) {
        if let made { scripts.add(made) }
        filter = made
        settled = true
        for tab in tabs where tab.waiting { start(tab) }
    }

    // MARK: Tabs

    private func touch(_ tab: Tab) { clock += 1; tab.used = clock }

    private func make(_ tab: Tab, _ given: WKWebViewConfiguration? = nil) -> WKWebView {
        let setup = given ?? WKWebViewConfiguration()
        if given == nil {
            setup.allowsInlineMediaPlayback = true
            setup.userContentController = scripts
            if tab.secret {
                apart = apart ?? .nonPersistent()
                setup.websiteDataStore = apart!
            }
        }
        let view = WKWebView(frame: card.bounds, configuration: setup)
        view.navigationDelegate = self
        view.uiDelegate = self
        view.allowsBackForwardNavigationGestures = true
        view.isHidden = true   // until it has something to show: an empty one is white, at night too
        view.translatesAutoresizingMaskIntoConstraints = false
        card.insertSubview(view, at: 0)
        NSLayoutConstraint.activate([
            view.topAnchor.constraint(equalTo: card.topAnchor),
            view.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: card.trailingAnchor),
            view.bottomAnchor.constraint(equalTo: card.bottomAnchor),
        ])
        tab.view = view
        tab.watching = [view.observe(\.url) { [weak self, weak tab] view, _ in
            MainActor.assumeIsolated {
                // Kept in the tab: WebKit forgets it when the page's process dies.
                guard let self, let tab, tab.lost == nil, let to = view.url, to.absoluteString != "about:blank" else { return }
                tab.url = to
                if tab === self.front, !self.field.isFirstResponder { self.name() }
                self.soon()
            }
        }, view.observe(\.title) { [weak self, weak tab] view, _ in
            MainActor.assumeIsolated {
                guard let self, let tab, tab.lost == nil, let title = view.title, !title.isEmpty else { return }
                tab.title = title
                self.soon()
            }
        }, view.observe(\.canGoBack) { [weak self, weak tab] _, _ in
            MainActor.assumeIsolated { if tab === self?.front { self?.canGoBack() } }
        }, view.observe(\.estimatedProgress) { [weak self, weak tab] _, _ in
            MainActor.assumeIsolated { if tab === self?.front { self?.loading() } }
        }, view.observe(\.isLoading) { [weak self, weak tab] _, _ in
            MainActor.assumeIsolated { if tab === self?.front { self?.loading() } }
        }]
        return view
    }

    private func drop(_ tab: Tab) {
        tab.watching = []
        tab.view?.stopLoading()
        tab.view?.removeFromSuperview()
        tab.view = nil
        tab.shown = false
        tab.posing = false
    }

    /// Opens the tab's address, or takes up its page and history where they were left.
    private func start(_ tab: Tab) {
        guard settled else { tab.waiting = true; return }
        tab.waiting = false
        guard let url = tab.url else { return }
        let view = tab.view ?? make(tab)
        if let way = tab.way {
            tab.way = nil
            view.interactionState = way
        } else {
            view.load(URLRequest(url: url))
        }
    }

    /// Puts a tab in front.
    func bring(_ tab: Tab) {
        if tab !== front {
            stopEditing()
            pose(front)
        }
        front = tab
        touch(tab)
        if tab.view == nil, tab.url != nil, tab.lost == nil { tab.died = false; start(tab) }
        trim(Self.live)
        render()
        soon()
    }

    private func trim(_ most: Int) {
        for tab in tabs.filter({ $0.view != nil }).sorted(by: { $0.used > $1.used }).dropFirst(most) where tab !== front && !tab.posing {
            if tab.shown && !tab.died && tab.lost == nil { tab.way = tab.view?.interactionState }
            drop(tab)
        }
    }

    override func didReceiveMemoryWarning() {
        super.didReceiveMemoryWarning()
        trim(1)
    }

    /// Takes the tab's picture while it can still be seen.
    private func pose(_ tab: Tab, _ then: @escaping () -> Void = {}) {
        guard let view = tab.view, tab.shown, !tab.died, tab.lost == nil, !view.isHidden, !tab.posing else { return }
        tab.posing = true
        let how = WKSnapshotConfiguration()
        how.snapshotWidth = 200
        view.takeSnapshot(with: how) { [weak self, weak tab] image, _ in
            guard let self, let tab else { return }
            tab.posing = false
            if let image { tab.picture = image }
            if tab !== self.front { tab.view?.isHidden = true }
            self.trim(Self.live)
            then()
        }
    }

    /// A new tab, or the empty one there already is.
    func open(secret: Bool) {
        let tab = tabs.first { $0.blank && $0.secret == secret } ?? Tab(secret: secret)
        if !tabs.contains(where: { $0 === tab }) { tabs.append(tab) }
        bring(tab)
        showGrid(false)
    }

    func close(_ tab: Tab) {
        guard let at = tabs.firstIndex(where: { $0 === tab }) else { return }
        tabs.remove(at: at)
        drop(tab)
        if !tabs.contains(where: \.secret) { apart = nil }   // its cookies and caches go with it
        if tab === front {
            // The next of its kind, else the one before; after the last private tab, the one last used.
            let next = tabs[at...].first { $0.secret == tab.secret } ?? tabs[..<at].last { $0.secret == tab.secret } ?? tabs.max { $0.used < $1.used }
            if next == nil { tabs = [Tab()] }
            bring(next ?? tabs[0])
        }
        keep()
        if !tab.secret { Tab.tidy(tabs) }
        showCount()
        if !grid.isHidden { grid.fill(moving: true) }
    }

    func showGrid(_ up: Bool) {
        guard grid.isHidden == up else { return }
        stopEditing()
        if up {
            let tab = front!
            pose(tab) { [weak self] in if self?.grid.isHidden == false { self?.grid.fill(moving: false) } }
            grid.isHidden = false
            grid.side(tab.secret)
            grid.reveal(tab)
        }
        grid.alpha = up ? 0 : 1
        UIView.animate(withDuration: 0.2) {
            self.grid.alpha = up ? 1 : 0
        } completion: { _ in
            if !up { self.grid.isHidden = true; self.grid.alpha = 1; self.style() }
            UIAccessibility.post(notification: .screenChanged, argument: nil)
        }
        style(grid: up)
    }

    /// Written a moment after a change, and at once when the app is left.
    private func soon() {
        guard !due else { return }
        due = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in if self?.due == true { self?.keep() } }
    }

    func keep() {
        due = false
        let mine = tabs.filter { !$0.secret }
        let now = mine.enumerated().max { $0.element.used < $1.element.used }?.offset ?? 0
        let what: [String: Any] = ["tabs": mine.map(\.saved), "active": now]
        guard let data = try? JSONSerialization.data(withJSONObject: what, options: .sortedKeys), data != written else { return }
        if Core.ask("keep", what)["ok"] != nil { written = data }
    }

    /// iOS keeps a picture of an app that is left: not of a private tab.
    func veil(_ on: Bool) { cover.isHidden = !(on && (front.secret || (!grid.isHidden && grid.secret))) }

    // MARK: The screen

    private func build() {
        // The page is a card, as on the desktop: round where it meets the bar, with a line one pixel fine around it.
        card.backgroundColor = Look.ground
        card.clipsToBounds = true
        card.layer.cornerRadius = Look.corner
        card.layer.maskedCorners = [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]

        back.setImage(Look.back, for: .normal)
        back.tintColor = Look.ink
        back.accessibilityLabel = Core.word("Back")
        back.addAction(UIAction { [weak self] _ in self?.goBack() }, for: .touchUpInside)

        mark.font = .systemFont(ofSize: 12, weight: .semibold)
        mark.adjustsFontSizeToFitWidth = true
        mark.textAlignment = .center
        mark.textColor = Look.ink
        mark.isUserInteractionEnabled = false
        mark.layer.cornerRadius = 8
        mark.layer.borderWidth = 2
        count.accessibilityLabel = Core.word("Tabs")
        count.addAction(UIAction { [weak self] _ in self?.showGrid(true) }, for: .touchUpInside)

        field.delegate = self
        field.textColor = Look.ink
        field.font = .preferredFont(forTextStyle: .body)
        field.adjustsFontForContentSizeCategory = true
        field.maximumContentSizeCategory = .extraExtraExtraLarge   // 23, about 1.3 times: the bar has one line
        field.attributedPlaceholder = NSAttributedString(string: Core.word("Search or enter address"), attributes: [.foregroundColor: Look.quiet])
        field.textAlignment = .center
        field.accessibilityLabel = Core.word("Address")
        field.tintColor = Look.ink
        field.layer.cornerRadius = Look.corner
        field.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 16, height: 1))
        field.rightView = UIView(frame: CGRect(x: 0, y: 0, width: 16, height: 1))
        field.leftViewMode = .always
        field.rightViewMode = .unlessEditing
        field.clearButtonMode = .whileEditing
        field.addAction(UIAction { [weak self] _ in self?.direct() }, for: .editingChanged)
        field.keyboardType = .webSearch
        field.returnKeyType = .go
        field.autocapitalizationType = .none
        field.autocorrectionType = .no
        field.spellCheckingType = .no

        var look = UIButton.Configuration.filled()
        look.title = Core.word("Reload")
        look.baseBackgroundColor = Look.ink
        look.baseForegroundColor = Look.ground
        look.cornerStyle = .fixed
        look.background.cornerRadius = Look.corner
        look.contentInsets = NSDirectionalEdgeInsets(top: 12, leading: 24, bottom: 12, trailing: 24)
        look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { was in
            var now = was
            now.font = Look.font(16, .semibold, .callout)
            return now
        }
        reload.configuration = look
        reload.isHidden = true
        reload.addAction(UIAction { [weak self] _ in self?.again() }, for: .touchUpInside)

        said.font = .preferredFont(forTextStyle: .callout)
        said.adjustsFontForContentSizeCategory = true
        said.textColor = Look.quiet
        said.textAlignment = .center
        said.numberOfLines = 0
        let notice = UIStackView(arrangedSubviews: [said, reload])
        notice.axis = .vertical
        notice.alignment = .center
        notice.spacing = 24
        room.isHidden = true

        progress.progressTintColor = Look.ink
        progress.trackTintColor = .clear
        progress.alpha = 0

        // A press beside the bar ends the editing of the address, and is still the page's.
        for part in [card, newTab] as [UIView] {
            let press = UITapGestureRecognizer(target: self, action: #selector(stopEditing))
            press.cancelsTouchesInView = false
            press.delegate = self
            part.addGestureRecognizer(press)
        }

        newTab.onOpen = { [weak self] in if let to = URL(string: $0) { self?.load(to) } }
        newTab.onAdd = { [weak self] in self?.addSite() }
        grid.tabs = { [weak self] in self?.tabs ?? [] }
        grid.front = { [weak self] in self?.front }
        grid.onOpen = { [weak self] in self?.bring($0); self?.showGrid(false) }
        grid.onClose = { [weak self] in self?.close($0) }
        grid.onNew = { [weak self] in self?.open(secret: $0) }
        grid.onDone = { [weak self] in self?.showGrid(false) }
        grid.onSide = { [weak self] in self?.style(grid: true) }
        grid.isHidden = true
        cover.backgroundColor = Look.frame
        cover.isHidden = true

        for (part, home) in [(newTab, view!), (card, view!), (under, view!), (bar, view!), (room, card), (notice, room), (progress, card),
                             (back, bar), (field, bar), (count, bar), (mark, count), (grid, view!), (cover, view!)] as [(UIView, UIView)] {
            part.translatesAutoresizingMaskIntoConstraints = false
            home.addSubview(part)
        }
        for part in [newTab, grid, cover] as [UIView] {
            NSLayoutConstraint.activate([
                part.topAnchor.constraint(equalTo: view.topAnchor), part.bottomAnchor.constraint(equalTo: view.bottomAnchor),
                part.leadingAnchor.constraint(equalTo: view.leadingAnchor), part.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            ])
        }
        // The keyboard lifts the bar over a page that keeps its size, and only for the address. For a field of its
        // own the page makes room by itself, as WebKit does, and the bar stays under the keyboard.
        let safe = view.safeAreaLayoutGuide
        resting = bar.bottomAnchor.constraint(equalTo: safe.bottomAnchor)
        lifted = bar.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor)
        beside = [field.leadingAnchor.constraint(equalTo: back.trailingAnchor, constant: 8),
                  field.trailingAnchor.constraint(equalTo: count.leadingAnchor, constant: -8)]
        alone = [field.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: Look.side),
                 field.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -Look.side)]
        NSLayoutConstraint.activate(beside + [
            card.topAnchor.constraint(equalTo: safe.topAnchor),
            card.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            card.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            card.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -Look.bar),
            bar.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            bar.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            bar.heightAnchor.constraint(equalToConstant: Look.bar),
            resting,
            back.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: Look.side),
            back.centerYAnchor.constraint(equalTo: bar.centerYAnchor),
            back.widthAnchor.constraint(equalToConstant: Look.touch),
            back.heightAnchor.constraint(equalToConstant: Look.touch),
            count.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -Look.side),
            count.centerYAnchor.constraint(equalTo: bar.centerYAnchor),
            count.widthAnchor.constraint(equalToConstant: Look.touch),
            count.heightAnchor.constraint(equalToConstant: Look.touch),
            mark.centerXAnchor.constraint(equalTo: count.centerXAnchor),
            mark.centerYAnchor.constraint(equalTo: count.centerYAnchor),
            mark.widthAnchor.constraint(equalToConstant: 24),
            mark.heightAnchor.constraint(equalToConstant: 24),
            field.centerYAnchor.constraint(equalTo: bar.centerYAnchor),
            field.heightAnchor.constraint(equalToConstant: Look.touch),
            under.topAnchor.constraint(equalTo: bar.bottomAnchor),   // the keyboard's corners are round, and would show the page
            under.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            under.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            under.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            progress.topAnchor.constraint(equalTo: card.topAnchor),
            progress.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            progress.trailingAnchor.constraint(equalTo: card.trailingAnchor),
            room.topAnchor.constraint(equalTo: card.topAnchor),
            room.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            room.trailingAnchor.constraint(equalTo: card.trailingAnchor),
            room.bottomAnchor.constraint(equalTo: card.bottomAnchor),
            room.contentLayoutGuide.widthAnchor.constraint(equalTo: room.frameLayoutGuide.widthAnchor),
            room.contentLayoutGuide.heightAnchor.constraint(greaterThanOrEqualTo: room.frameLayoutGuide.heightAnchor),
            notice.leadingAnchor.constraint(equalTo: room.contentLayoutGuide.leadingAnchor, constant: 32),
            notice.trailingAnchor.constraint(equalTo: room.contentLayoutGuide.trailingAnchor, constant: -32),
            notice.topAnchor.constraint(greaterThanOrEqualTo: room.contentLayoutGuide.topAnchor, constant: 24),
            notice.bottomAnchor.constraint(lessThanOrEqualTo: room.contentLayoutGuide.bottomAnchor, constant: -24),
            notice.centerYAnchor.constraint(equalTo: room.contentLayoutGuide.centerYAnchor),
            reload.heightAnchor.constraint(greaterThanOrEqualToConstant: 48),
        ])
    }

    /// Everything on the screen, from the tab in front.
    private func render() {
        card.isHidden = front.blank
        newTab.isHidden = !front.blank
        newTab.secret = front.secret
        for tab in tabs where tab !== front && !tab.posing { tab.view?.isHidden = true }
        if let view = front.view {
            view.isHidden = !front.shown || front.lost != nil || front.died
            for tab in tabs where tab.posing && tab !== front { tab.view.map(card.sendSubviewToBack) }   // being drawn, under it
        }
        room.isHidden = front.lost == nil && !front.died
        reload.isHidden = room.isHidden
        said.isHidden = front.lost == nil
        said.text = front.why
        if !field.isFirstResponder { name() }
        canGoBack()
        loading()
        showCount()
        style(grid: !grid.isHidden)
    }

    private func showCount() {
        let n = tabs.filter { $0.secret == front.secret }.count
        mark.text = n > 99 ? "99+" : "\(n)"
        count.accessibilityValue = "\(n)"
    }

    /// Private is dark, whatever the phone is, so that it is never in doubt. On the new tab the bar lies on the background.
    private func style(grid up: Bool = false) {
        overrideUserInterfaceStyle = (up ? grid.secret : front.secret) ? .dark : .unspecified
        let editing = field.isFirstResponder, clear = front.blank && !editing
        view.backgroundColor = Look.frame
        bar.backgroundColor = clear ? .clear : Look.frame
        under.backgroundColor = bar.backgroundColor
        field.backgroundColor = editing || front.blank ? Look.grey(0xff, editing ? 0x1c : 0x2d) : Look.wash
        lines()
    }

    /// Lines that are layers', so they are told of light and dark: the count's, and the one around the address while it is edited.
    private func lines() {
        field.layer.borderWidth = field.isFirstResponder ? 2 : 0
        field.layer.borderColor = Look.ink.resolvedColor(with: traitCollection).cgColor
        mark.layer.borderColor = field.layer.borderColor
    }

    override func traitCollectionDidChange(_ before: UITraitCollection?) {
        super.traitCollectionDidChange(before)
        if front != nil { lines() }
    }

    private func lift(_ up: Bool) {
        (up ? resting : lifted).isActive = false
        (up ? lifted : resting).isActive = true
        NSLayoutConstraint.deactivate(up ? beside : alone)
        NSLayoutConstraint.activate(up ? alone : beside)
        back.isHidden = up
        count.isHidden = up
        style()
        UIView.animate(withDuration: 0.25) { self.view.layoutIfNeeded() }
    }

    private func loading() {
        let on = page?.isLoading ?? false
        if on && progress.alpha == 0 { progress.setProgress(0, animated: false) }
        if on || progress.alpha > 0 { progress.setProgress(Float(page?.estimatedProgress ?? 0), animated: on && !UIAccessibility.isReduceMotionEnabled) }
        UIView.animate(withDuration: 0.2) { self.progress.alpha = on ? 1 : 0 }
    }

    private func canGoBack() {
        let can = (page?.canGoBack ?? false) || (front.lost != nil && front.shown)
        back.isEnabled = can
        back.alpha = can ? 1 : 0.4
    }

    func gestureRecognizer(_ one: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    @objc func stopEditing() { field.resignFirstResponder() }

    private func addSite(_ why: String? = nil, _ typed: String = "") {
        let ask = UIAlertController(title: Core.word("Add a site"), message: why, preferredStyle: .alert)
        ask.addTextField {
            $0.placeholder = Core.word("Site address")
            $0.text = typed
            $0.keyboardType = .URL
            $0.autocapitalizationType = .none
            $0.autocorrectionType = .no
        }
        ask.addAction(UIAlertAction(title: Core.word("Close"), style: .cancel))
        let add = UIAlertAction(title: Core.word("Add"), style: .default) { [weak self, weak ask] _ in
            let typed = ask?.textFields?.first?.text ?? ""
            let said = Core.ask("add tile", ["text": typed])
            self?.newTab.fill()
            if let no = said["no"] as? String { self?.addSite(no, typed) }
        }
        ask.addAction(add)
        ask.preferredAction = add
        present(ask, animated: true)
    }

    // MARK: The page

    func load(_ to: URL) {
        front.lost = nil
        front.died = false
        front.way = nil
        front.url = to
        front.title = ""
        if front.view == nil { _ = make(front) }
        start(front)
        trim(Self.live)
        render()
        soon()
    }

    /// From a page that could not be opened, back to the one that is still there.
    private func goBack() {
        guard front.lost != nil else { _ = page?.goBack(); return }
        front.lost = nil
        front.url = page?.url ?? front.url
        front.title = page?.title ?? ""
        render()
        soon()
    }

    func again() {
        if let lost = front.lost { load(lost); return }
        front.died = false
        page?.reload()
        render()
    }

    /// For the test: tabs as a start finds them.
    func add(_ more: [Tab]) { tabs += more; showCount(); keep() }

    /// For the test: the ad blocker off and on.
    func shield(_ on: Bool) {
        scripts.removeAllContentRuleLists()
        if on, let filter { scripts.add(filter) }
        page?.reload()
    }

    /// The site's name, or the whole address while it is being edited.
    private func name() {
        let editing = field.isFirstResponder
        field.textAlignment = editing ? .natural : .center
        // A name too long loses its beginning: its end says whose site it is.
        let line = NSMutableParagraphStyle()
        line.alignment = field.textAlignment
        line.lineBreakMode = editing ? .byTruncatingTail : .byTruncatingHead
        field.defaultTextAttributes[.paragraphStyle] = line
        field.text = url.flatMap { Core.ask(editing ? "editable" : "host", ["url": $0.absoluteString])["text"] as? String } ?? ""
        direct()
    }

    /// An address reads from the left in every language; only words that begin in Arabic's or Urdu's letters don't.
    private func direct() {
        guard field.markedTextRange == nil, let all = field.textRange(from: field.beginningOfDocument, to: field.endOfDocument) else { return }
        let first = field.text?.unicodeScalars.first { $0.properties.isAlphabetic }?.value
        let right = first.map { (0x590...0x8ff).contains($0) || (0xfb1d...0xfdff).contains($0) || (0xfe70...0xfeff).contains($0) } ?? false
        field.setBaseWritingDirection(field.text?.isEmpty != false ? .natural : right ? .rightToLeft : .leftToRight, for: all)
    }

    func textFieldDidBeginEditing(_ field: UITextField) {
        name()
        lift(true)
        // Once the touch that began the editing is over, or it would put the caret where it landed.
        DispatchQueue.main.async { field.selectAll(nil) }
    }

    func textFieldDidEndEditing(_ field: UITextField) {
        name()
        lift(false)
    }

    func textFieldShouldReturn(_ field: UITextField) -> Bool {
        if let to = Core.ask("go", ["text": field.text ?? ""])["url"] as? String, let url = URL(string: to) {
            stopEditing()
            load(url)
        }
        return false
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        heard.append("\(message.body)")
    }

    private func tab(_ view: WKWebView) -> Tab? { tabs.first { $0.view === view } }

    // Shown once the first of it is here: until then it is an empty white, over a dark app too.
    func webView(_ view: WKWebView, didCommit navigation: WKNavigation!) {
        guard let tab = tab(view) else { return }
        (tab.shown, tab.lost, tab.died) = (true, nil, false)
        if tab === front { render() }
    }

    // Nothing of it came: the card says why. A download, or one that another took the place of, is not a failure.
    func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        let why = error as NSError
        guard let tab = tab(view), why.code != NSURLErrorCancelled, !(why.domain == "WebKitErrorDomain" && why.code == 102) else { return }
        tab.lost = why.userInfo[NSURLErrorFailingURLErrorKey] as? URL ?? tab.url
        tab.url = tab.lost
        tab.title = ""
        tab.why = Core.word("The page couldn't open: {why}").replacingOccurrences(of: "{why}", with: "\u{2068}\(why.localizedDescription)\u{2069}")   // kept apart: it may read the other way
        guard tab === front else { return }
        render()
        if grid.isHidden { UIAccessibility.post(notification: .screenChanged, argument: said) }
    }

    func webViewWebContentProcessDidTerminate(_ view: WKWebView) {
        guard let tab = tab(view) else { return }
        if tab === front { tab.died = true; render() } else { drop(tab) }   // one behind opens again when it is looked at
    }

    // A link that asks for a window of its own gets a tab, beside the one it is in and as private as it.
    func webView(_ view: WKWebView, createWebViewWith setup: WKWebViewConfiguration, for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        guard let from = tab(view), let at = tabs.firstIndex(where: { $0 === from }) else { return nil }
        let tab = Tab(secret: from.secret)
        tab.url = action.request.url.flatMap { $0.absoluteString.isEmpty ? nil : $0 }
        let made = make(tab, setup)
        tabs.insert(tab, at: at + 1)
        bring(tab)
        return made
    }

    func webViewDidClose(_ view: WKWebView) {
        if let tab = tab(view) { close(tab) }
    }
}

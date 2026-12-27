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

    /// The app's own name: Antarjāla, or Jñānadvāra from the same source.
    static let name = Bundle.main.infoDictionary?["CFBundleName"] as? String ?? "Antarjāla"

    /// A label in the language in use.
    static func word(_ en: String) -> String { ask("word", ["text": en])["text"] as? String ?? en }

    /// A sentence with {names} in it.
    static func fill(_ en: String, _ with: [String: String]) -> String { ask("fill", ["text": en, "with": with])["text"] as? String ?? en }

    static let dir: URL = {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("antarjala")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }()

    static func open(_ lang: String) { _ = ask("open", ["dir": dir.path, "lang": lang]) }

    /// The history is long: what is asked of it is asked beside the screen's own work, one after the other.
    private static let beside = DispatchQueue(label: "core", qos: .userInitiated)
    static func later<T>(_ op: String, _ with: [String: Any], _ make: @escaping ([String: Any]) -> T, then: @escaping (T) -> Void) {
        beside.async {
            let made = make(ask(op, with))
            DispatchQueue.main.async { then(made) }
        }
    }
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
        let window = UIWindow(windowScene: scene), screen = Screen()
        screen.loadViewIfNeeded()
        screen.dress(window)
        window.rootViewController = screen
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
final class Screen: UIViewController, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler, UITextFieldDelegate, UIGestureRecognizerDelegate, UIScrollViewDelegate {
    private(set) var tabs: [Tab] = []
    private(set) var front: Tab!
    var page: WKWebView? { front.view }
    var url: URL? { front.url }
    let field = UITextField()
    let back = UIButton(type: .system), count = UIButton(type: .system), reload = UIButton(type: .system)
    private(set) lazy var grid = Grid()   // both are made once the core has the language and the bookmarks
    private(set) lazy var newTab = NewTab()
    private(set) lazy var vault = Vault(self)
    private(set) lazy var passkeys = Passkeys(self)
    struct AiTurn { let role: String; let content: String; let site: String }
    var aiTurns: [AiTurn] = []
    let menu = UIButton(type: .system), over = UIButton(type: .custom), strip = UIButton(type: .custom)
    let offers = Offers()
    let bar = UIView()
    private let under = UIView(), mark = UILabel(), shade = UIView()
    let card = Card(line: Look.line)
    private let said = UILabel(), stopped = UILabel()
    private let room = UIScrollView()   // it scrolls for the largest text on a phone held sideways
    private let progress = UIProgressView(progressViewStyle: .bar)
    private let cover = UIView()
    private var resting: NSLayoutConstraint!, lifted: NSLayoutConstraint!
    private var high: NSLayoutConstraint!, deep: NSLayoutConstraint!   // the bar, and the page above it
    private var low: [NSLayoutConstraint] = [], up: [NSLayoutConstraint] = []   // the bar at the bottom, and at the top
    private(set) var prefs: [String: Any] = [:]
    private(set) var groups: [TabGroup] = []
    private(set) var small = false                     // the bar is a strip, while one reads
    private var turned: CGFloat = 0, seen: CGFloat = 0 // where the scrolling turned, and where it is
    private var typed = "", asked = 0                  // in the field, without the rest that was offered
    private var dark = false
    private weak var home: UIWindow?   // this screen's view leaves it while Settings covers it
    var onTop: Bool { prefs["bar"] as? String == "top" }
    private var beside: [NSLayoutConstraint] = [], alone: [NSLayoutConstraint] = []   // the address, with its neighbours and without
    private(set) var heard: [String] = []
    private(set) var filter: WKContentRuleList?
    private var settled = false
    private var clock = 0
    private var due = false, written = Data()
    private let scripts = WKUserContentController()
    private var pageScripts: [WKUserScript] = []
    private var passkeyScript = "", keyed = false   // in pages only where Bitwarden keeps the passwords
    private var apart: WKWebsiteDataStore?   // the private tabs', in memory, for as long as there is one

    /// Pages kept live: the one in front and the two used before it.
    static let live = 3

    override func viewDidLoad() {
        super.viewDidLoad()
        Core.open(Locale.preferredLanguages.first ?? "en")
        prefs = Core.ask("settings")
        Ease.read(prefs)

        let words = Core.ask("page")
        for name in ["proof", "searchPage", "ready"] { scripts.add(self, name: name) }
        scripts.add(self, contentWorld: Vault.world, name: "searchForms")
        scripts.add(self, name: "searchPasskey")
        passkeyScript = words["passkeys"] as? String ?? ""
        keyed = prefs["passwords"] as? String == "bitwarden"
        vault.keepPasskeyKey()
        for (name, topOnly) in [("bridge", false), ("page", true)] {
            pageScripts.append(WKUserScript(source: words[name] as? String ?? "", injectionTime: .atDocumentStart, forMainFrameOnly: topOnly))
        }
        if let forms = words["forms"] as? String, !forms.isEmpty {
            pageScripts.append(WKUserScript(source: forms, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: Vault.world))
        }
        // As soon as there is a page to see whether it is light, and before it is whole.
        pageScripts.append(WKUserScript(source: "window.webkit.messageHandlers.ready.postMessage('')", injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        pageScripts.append(Ease.script)
        eased()
        home.map(wear)   // the window was dressed before its settings were read
        Downloads.shared.say = { [weak self] in self?.note($0) }
        Downloads.shared.page = { [weak self] secret in self?.fetcher(secret) }

        let last = Core.ask("tabs")
        tabs = (last["tabs"] as? [[String: Any]] ?? []).map { Tab(kept: $0) }
        groups = (last["groups"] as? [[String: Any]] ?? []).compactMap(TabGroup.init(kept:))
        for tab in tabs where !groups.contains(where: { $0.id == tab.group }) { tab.group = 0 }
        if tabs.isEmpty { tabs = [Tab()] }
        front = tabs[min(max(0, last["active"] as? Int ?? 0), tabs.count - 1)]
        touch(front)
        build()
        Tab.tidy(tabs)
        bring(front)

        // A page waits for the ad blocker; one that could not be made is said so, and pages load without it.
        block(words["shield"] as? String ?? "") { [weak self] in
            guard let self else { return }
            self.settled = true
            for tab in self.tabs where tab.waiting { self.start(tab) }
        }
        #if SELFTEST
        Script.start(self)
        #endif
    }

    /// Puts the rules in force; none of them, when blocking is off. WebKit keeps what it made of them, so it is made
    /// again only when they have changed: for a new version, or for a site that is left alone.
    private func block(_ rules: String, _ then: @escaping () -> Void) {
        let put = { [weak self] (made: WKContentRuleList?) in
            guard let self else { return }
            self.scripts.removeAllContentRuleLists()
            if let made { self.scripts.add(made) }
            self.filter = made
            then()
        }
        guard !rules.isEmpty, let store = WKContentRuleListStore.default() else { return put(nil) }
        let id = "shield-" + SHA256.hash(data: Data(rules.utf8)).prefix(8).map { String(format: "%02x", $0) }.joined()
        store.lookUpContentRuleList(forIdentifier: id) { kept, _ in
            if let kept { return put(kept) }
            store.compileContentRuleList(forIdentifier: id, encodedContentRuleList: rules) { made, why in
                if made == nil { NSLog("No ad blocking: %@", "\(String(describing: why))") }
                put(made)
                store.getAvailableContentRuleListIdentifiers { all in
                    for old in all ?? [] where old != id { store.removeContentRuleList(forIdentifier: old) { _ in } }
                }
            }
        }
    }

    // MARK: Tabs

    private func touch(_ tab: Tab) { clock += 1; tab.used = clock }

    /// A page never shown, to ask for a file with when no tab is: a private one keeps to the private tabs' store.
    private var fetchers: [Bool: WKWebView] = [:]
    private func fetcher(_ secret: Bool) -> WKWebView {
        if let view = fetchers[secret] { return view }
        let setup = WKWebViewConfiguration()
        if secret {
            apart = apart ?? .nonPersistent()
            setup.websiteDataStore = apart!
        }
        let view = WKWebView(frame: .zero, configuration: setup)
        fetchers[secret] = view
        return view
    }

    private func make(_ tab: Tab, _ given: WKWebViewConfiguration? = nil) -> WKWebView {
        let setup = given ?? WKWebViewConfiguration()
        if given == nil {
            setup.allowsInlineMediaPlayback = true
            Ease.setUp(setup)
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
        view.isFindInteractionEnabled = true
        view.scrollView.delegate = self
        view.isHidden = true   // until it has something to show: an empty one is white, at night too
        view.translatesAutoresizingMaskIntoConstraints = false
        card.insertSubview(view, at: 0)
        NSLayoutConstraint.activate([
            view.topAnchor.constraint(equalTo: card.topAnchor),
            view.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            view.trailingAnchor.constraint(equalTo: card.trailingAnchor),
        ])
        hem(tab, view)
        tab.view = view
        tab.watching = [view.observe(\.url) { [weak self, weak tab] view, _ in
            MainActor.assumeIsolated {
                // Kept in the tab: WebKit forgets it when the page's process dies.
                guard let self, let tab, tab.lost == nil, tab.starting == nil, let to = view.url, to.absoluteString != "about:blank" else { return }
                tab.url = to
                if tab === self.front, !self.field.isFirstResponder { self.name() }
                self.soon()
            }
        }, view.observe(\.title) { [weak self, weak tab] view, _ in
            MainActor.assumeIsolated {
                guard let self, let tab, tab.lost == nil, let title = view.title, !title.isEmpty else { return }
                tab.title = title
                if tab.owed { self.visited(tab) }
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

    /// Whether the person has this tab's page before them, with nothing over it.
    func reads(_ tab: Tab) -> Bool { tab === front && presentedViewController == nil && grid.isHidden && tab.view?.window != nil && !field.isFirstResponder }

    private func drop(_ tab: Tab) {
        passkeys.gone(tab)
        tab.watching = []
        tab.view?.stopLoading()
        tab.view?.removeFromSuperview()
        tab.view = nil
        tab.starting = nil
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
            tab.asked = view.load(URLRequest(url: url))
        }
    }

    /// Puts a tab in front.
    func bring(_ tab: Tab) {
        if tab !== front {
            stopEditing()
            passkeys.decline()
            pose(front)
        }
        front = tab
        shrink(false, moving: false)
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

    /// An address in a tab of its own.
    func open(_ url: URL, secret: Bool) {
        let tab = Tab(secret: secret)
        tabs.insert(tab, at: secret == front.secret ? tabs.firstIndex { $0 === front }! + 1 : tabs.count)
        if secret == front.secret { tab.group = front.group }   // opened from a tab in a group, it joins it
        bring(tab)
        load(url)
    }

    func close(_ tab: Tab) {
        guard let at = tabs.firstIndex(where: { $0 === tab }) else { return }
        tabs.remove(at: at)
        drop(tab)
        if !tabs.contains(where: \.secret) { apart = nil; fetchers[true] = nil }   // its cookies and caches go with it
        if tab === front {
            // The next of its kind, else the one before; after the last private tab, the one last used.
            let next = tabs[at...].first { $0.secret == tab.secret } ?? tabs[..<at].last { $0.secret == tab.secret } ?? tabs.max { $0.used < $1.used }
            if next == nil { tabs = [Tab()] }
            bring(next ?? tabs[0])
        }
        groups.removeAll { group in !tabs.contains { $0.group == group.id && $0.secret == group.secret } }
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
        let what: [String: Any] = ["tabs": mine.map(\.saved), "active": now, "groups": groups.filter { !$0.secret }.map(\.saved)]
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
        menu.setImage(Look.menu, for: .normal)
        menu.tintColor = Look.ink
        menu.addAction(UIAction { [weak self] _ in self?.showMenu() }, for: .touchUpInside)
        // Over the name while it is one: a tap makes it the address, a long press opens the menu.
        over.isAccessibilityElement = false
        over.addAction(UIAction { [weak self] _ in self?.field.becomeFirstResponder() }, for: .touchUpInside)
        over.addGestureRecognizer(UILongPressGestureRecognizer(target: self, action: #selector(held)))
        strip.addAction(UIAction { [weak self] _ in self?.shrink(false) }, for: .touchUpInside)
        strip.alpha = 0
        strip.isHidden = true
        strip.titleLabel?.lineBreakMode = .byTruncatingHead
        shade.backgroundColor = Look.ground.withAlphaComponent(0.74)
        shade.isUserInteractionEnabled = false
        shade.isHidden = true
        offers.isHidden = true
        back.addAction(UIAction { [weak self] _ in self?.goBack() }, for: .touchUpInside)

        mark.font = .systemFont(ofSize: 12, weight: .semibold)
        mark.adjustsFontSizeToFitWidth = true
        mark.textAlignment = .center
        mark.textColor = Look.ink
        mark.isUserInteractionEnabled = false
        mark.layer.cornerRadius = 8
        mark.layer.borderWidth = 2
        count.addAction(UIAction { [weak self] _ in self?.showGrid(true) }, for: .touchUpInside)

        field.delegate = self
        field.textColor = Look.ink
        field.font = Look.font(.body)
        field.adjustsFontForContentSizeCategory = true
        field.maximumContentSizeCategory = .extraExtraExtraLarge   // 23, about 1.3 times: the bar has one line
        field.textAlignment = .center
        field.tintColor = Look.ink
        field.layer.cornerRadius = Look.corner
        field.leftView = UIView(frame: CGRect(x: 0, y: 0, width: Look.touch, height: 1))   // the menu's button
        field.rightView = UIView(frame: CGRect(x: 0, y: 0, width: 16, height: 1))
        field.leftViewMode = .always
        field.rightViewMode = .unlessEditing
        field.clearButtonMode = .whileEditing
        field.addAction(UIAction { [weak self] _ in self?.direct(); self?.offer() }, for: .editingChanged)
        field.keyboardType = .webSearch
        field.returnKeyType = .go
        field.autocapitalizationType = .none
        field.autocorrectionType = .no
        field.spellCheckingType = .no

        var look = UIButton.Configuration.filled()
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

        said.font = Look.font(.callout)
        said.adjustsFontForContentSizeCategory = true
        said.textColor = Look.quiet
        said.textAlignment = .center
        said.numberOfLines = 0
        stopped.font = Look.font(24, .semibold, .title2)
        stopped.adjustsFontForContentSizeCategory = true
        stopped.textColor = Look.ink
        stopped.textAlignment = .center
        stopped.numberOfLines = 0
        let notice = UIStackView(arrangedSubviews: [stopped, said, reload])
        notice.axis = .vertical
        notice.alignment = .center
        notice.spacing = 24
        notice.setCustomSpacing(8, after: stopped)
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
        grid.groups = { [weak self] in self?.groups ?? [] }
        grid.act = { [weak self] in self?.group($0) }
        grid.isHidden = true
        cover.backgroundColor = Look.frame
        cover.isHidden = true

        for (part, home) in [(newTab, view!), (card, view!), (under, view!), (bar, view!), (room, card), (notice, room), (progress, card), (shade, card),
                             (strip, bar), (back, bar), (field, bar), (over, bar), (menu, bar), (count, bar), (mark, count), (offers, view!), (grid, view!), (cover, view!)] as [(UIView, UIView)] {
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
        high = bar.heightAnchor.constraint(equalToConstant: Look.bar)
        deep = card.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -Look.bar)
        low = [card.topAnchor.constraint(equalTo: safe.topAnchor), deep, resting,
               under.topAnchor.constraint(equalTo: bar.bottomAnchor),   // the keyboard's corners are round, and would show the page
               under.bottomAnchor.constraint(equalTo: view.bottomAnchor),
               offers.bottomAnchor.constraint(equalTo: bar.topAnchor, constant: -8),
               offers.topAnchor.constraint(greaterThanOrEqualTo: safe.topAnchor, constant: 8)]
        up = [bar.topAnchor.constraint(equalTo: safe.topAnchor), card.topAnchor.constraint(equalTo: bar.bottomAnchor),
              card.bottomAnchor.constraint(equalTo: view.bottomAnchor),
              under.topAnchor.constraint(equalTo: view.topAnchor), under.bottomAnchor.constraint(equalTo: bar.topAnchor),
              offers.topAnchor.constraint(equalTo: bar.bottomAnchor, constant: 8),
              offers.bottomAnchor.constraint(lessThanOrEqualTo: view.keyboardLayoutGuide.topAnchor, constant: -8)]
        NSLayoutConstraint.activate(beside + [
            card.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            card.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            bar.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            bar.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            high,
            offers.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: Look.side),
            offers.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -Look.side),
            menu.leadingAnchor.constraint(equalTo: field.leadingAnchor),
            menu.centerYAnchor.constraint(equalTo: bar.centerYAnchor),
            menu.widthAnchor.constraint(equalToConstant: Look.touch),
            menu.heightAnchor.constraint(equalToConstant: Look.touch),
            over.leadingAnchor.constraint(equalTo: menu.trailingAnchor),
            over.trailingAnchor.constraint(equalTo: field.trailingAnchor),
            over.topAnchor.constraint(equalTo: field.topAnchor),
            over.bottomAnchor.constraint(equalTo: field.bottomAnchor),
            strip.topAnchor.constraint(equalTo: bar.topAnchor),
            strip.bottomAnchor.constraint(equalTo: bar.bottomAnchor),
            strip.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 16),
            strip.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
            shade.topAnchor.constraint(equalTo: card.topAnchor),
            shade.bottomAnchor.constraint(equalTo: card.bottomAnchor),
            shade.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            shade.trailingAnchor.constraint(equalTo: card.trailingAnchor),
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
        label()
        place()
    }

    /// Every word on this screen, in the language in use.
    private func label() {
        back.accessibilityLabel = Core.word("Back")
        menu.accessibilityLabel = Core.word("Menu")
        count.accessibilityLabel = Core.word("Tabs")
        field.attributedPlaceholder = NSAttributedString(string: Core.word("Search or enter address"), attributes: [.foregroundColor: Look.quiet])
        field.accessibilityLabel = Core.word("Address")
        field.accessibilityCustomActions = [UIAccessibilityCustomAction(name: Core.word("Menu")) { [weak self] _ in self?.showMenu(); return true }]
        reload.configuration?.title = Core.word("Reload")
        stopped.text = Core.word("This page stopped")
    }

    /// The bar at the bottom or at the top, and all that goes with it.
    private func place() {
        let top = onTop
        lifted.isActive = false
        NSLayoutConstraint.deactivate(top ? low : up)
        NSLayoutConstraint.activate(top ? up : low)
        card.layer.maskedCorners = top ? [.layerMinXMinYCorner, .layerMaxXMinYCorner] : [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]
        // As a card: round where it meets the bar, with its fine line. Edge to edge: neither.
        let asCard = prefs["page_card"] as? Bool ?? true
        card.layer.cornerRadius = asCard ? Look.corner : 0
        card.line = asCard ? nil : 0
        newTab.top = top
        grid.top = top
        offers.top = top
        for tab in tabs { if let view = tab.view { hem(tab, view) } }
    }

    /// Where a page ends. At the bottom it reaches under the bar as far as the strip leaves free, and is told how much
    /// of that is covered: so it keeps its size while the bar moves. Before iOS 26 it can't be told, and the bar stays.
    private func hem(_ tab: Tab, _ view: WKWebView) {
        tab.hem?.isActive = false
        tab.hem = canShrink ? view.bottomAnchor.constraint(equalTo: self.view.safeAreaLayoutGuide.bottomAnchor, constant: -Look.strip)
                            : view.bottomAnchor.constraint(equalTo: card.bottomAnchor)
        tab.hem?.isActive = true
        fit(view)
    }

    private var canShrink: Bool { if #available(iOS 26, *) { return !onTop } else { return false } }

    private func fit(_ view: WKWebView) {
        guard #available(iOS 26, *) else { return }
        let covered = UIEdgeInsets(top: 0, left: 0, bottom: canShrink && !small ? Look.bar - Look.strip : 0, right: 0)
        if view.obscuredContentInsets != covered { view.obscuredContentInsets = covered }
    }

    // MARK: The strip

    func scrollViewDidScroll(_ scroll: UIScrollView) {
        guard scroll === page?.scrollView, scroll.isTracking || scroll.isDecelerating else { return }
        moved(to: scroll.contentOffset.y, of: scroll.contentSize.height - scroll.bounds.height)
    }

    func scrollViewShouldScrollToTop(_: UIScrollView) -> Bool { shrink(false); return true }

    /// Down by a good part of a line or two: one reads. Up by as much, or at the top: one looks for the bar.
    func moved(to y: CGFloat, of end: CGFloat) {
        guard canShrink, y <= end || y <= 0 else { return }   // past the end it only springs back
        if (y - seen) * (seen - turned) < 0 { turned = seen }
        seen = y
        if y <= 0 || turned - y > 48 { shrink(false) } else if y - turned > 48, end > 200 { shrink(true) }
    }

    func shrink(_ to: Bool, moving: Bool = true) {
        let to = to && canShrink && !field.isFirstResponder && grid.isHidden && !front.blank && front.lost == nil && !UIAccessibility.isVoiceOverRunning
        guard to != small else { return }
        small = to
        if let page { (turned, seen) = (page.scrollView.contentOffset.y, page.scrollView.contentOffset.y) }
        strip.setAttributedTitle(Menu.named(Core.ask("host", ["url": url?.absoluteString ?? ""])["text"] as? String ?? "", .footnote, min(traitCollection.preferredContentSizeCategory, .extraExtraExtraLarge)), for: .normal)
        high.constant = to ? Look.strip : Look.bar
        deep.constant = -high.constant
        strip.isHidden = false
        let parts = [back, field, over, menu, count] as [UIView]
        let change = {
            self.strip.alpha = to ? 1 : 0
            for part in parts { part.alpha = to ? 0 : part === self.back && !self.back.isEnabled ? 0.4 : 1 }
            self.view.layoutIfNeeded()
        }
        let end = { (_: Bool) in
            self.strip.isHidden = !self.small
            for part in parts { part.isUserInteractionEnabled = !self.small }
            for tab in self.tabs { if let view = tab.view { self.fit(view) } }
        }
        if moving && !UIAccessibility.isReduceMotionEnabled { UIView.animate(withDuration: 0.2, delay: 0, options: [.allowUserInteraction, .beginFromCurrentState], animations: change, completion: end) } else { change(); end(true) }
    }

    /// Its window's light, and the way its language is read.
    func dress(_ window: UIWindow) {
        home = window
        window.backgroundColor = Look.frame
        wear(window)
        window.registerForTraitChanges([UITraitUserInterfaceStyle.self]) { [weak self] (window: UIWindow, _) in self?.lit(window) }
        lit(window)
    }

    private func wear(_ window: UIWindow) {
        window.overrideUserInterfaceStyle = ["light": .light, "dark": .dark][prefs["theme"] as? String ?? ""] ?? .unspecified
        let way: UITraitEnvironmentLayoutDirection = Speech.right ? .rightToLeft : .leftToRight
        window.traitOverrides.layoutDirection = way
        // The text size chosen in Settings, for every screen; without one, the phone's.
        if let size = Look.chosen { window.traitOverrides.preferredContentSizeCategory = size }
        else if window.traitOverrides.contains(UITraitPreferredContentSizeCategory.self) { window.traitOverrides.remove(UITraitPreferredContentSizeCategory.self) }
        // Without a new start iOS aligns words as the language it started in is read; every view made from now on is told.
        UIView.appearance().semanticContentAttribute = way == .rightToLeft ? .forceRightToLeft : .forceLeftToRight
    }

    /// The scripts every page starts with, easier reading as Settings has it among them; pages already open are dressed apart.
    private func eased() {
        scripts.removeAllUserScripts()
        pageScripts.forEach(scripts.addUserScript)
        if keyed { scripts.addUserScript(WKUserScript(source: passkeyScript, injectionTime: .atDocumentStart, forMainFrameOnly: true)) }
        scripts.addUserScript(WKUserScript(source: Ease.call, injectionTime: .atDocumentStart, forMainFrameOnly: false))
    }

    private func lit(_ window: UIWindow) {
        dark = window.traitCollection.userInterfaceStyle == .dark
        newTab.dress(prefs, night: dark)
        style(grid: !grid.isHidden)
        for tab in tabs { dusk(tab) }
    }

    /// After a change in Settings; the reason, when it was not taken.
    @discardableResult
    func set(_ name: String, _ value: Any) -> String? {
        let said = Core.ask("set", ["name": name, "value": value])
        settled(name)
        return said["no"] as? String
    }

    func settled(_ name: String?) {
        prefs = Core.ask("settings")
        if name == nil || name == "passwords" || name == "passkey_password" { vault.keepPasskeyKey() }
        if keyed != (prefs["passwords"] as? String == "bitwarden") {
            // A page has its scripts from its start: those open are opened again.
            keyed.toggle()
            eased()
            for tab in tabs where tab.shown && tab.lost == nil && !tab.died { tab.view?.reload() }
        }
        guard let window = home else { return }
        switch name {
        case "theme": wear(window); lit(window)
        case "text_size", "easy_read", "calm":
            Ease.read(prefs)
            eased()
            wear(window)
            for tab in tabs { tab.view.map(Ease.dress) }
        case "dusk", "wall", "wall_value", "wall_strength", "wall_behind", "private_look": lit(window)
        case "page_card": place()
        case "bar": shrink(false, moving: false); place(); if front.url != nil, front.view == nil, front.lost == nil { start(front) }; render()
        case "shield": block(Core.ask("page")["shield"] as? String ?? "") { [weak self] in self?.page?.reload() }
        default: break
        }
    }

    /// The language has changed.
    func speak() {
        home.map(wear)
        label()
        newTab.words()
        grid.words()
        render()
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
        stopped.isHidden = !front.died
        said.text = front.died ? Core.word("It stopped three times in a row, so it wasn't opened again. Your other tabs are fine.") : front.why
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

    /// Private is dark, whatever the phone is, so that it is never in doubt, unless it is to look like the other tabs.
    /// On the new tab the bar lies on the background, and on the grid when the background is behind it too.
    private func style(grid up: Bool = false) {
        newTab.dress(prefs, night: dark)
        grid.dress(prefs, night: dark)
        let noir = prefs["private_look"] as? String != "own"
        let shut = noir && (up ? grid.secret : front.secret)
        let over = up ? grid.dark : front.blank && newTab.dark   // words on the background are light on a dark one
        let pale = (up ? !grid.backdrop.isHidden : front.blank) && !dark
        overrideUserInterfaceStyle = shut || over ? .dark : pale ? .light : .unspecified
        let editing = field.isFirstResponder, clear = front.blank && !editing
        view.backgroundColor = Look.frame
        shade.isHidden = !editing || front.blank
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
        if up { shrink(false, moving: false) }
        if !onTop {
            (up ? resting : lifted).isActive = false
            (up ? lifted : resting).isActive = true
        }
        NSLayoutConstraint.deactivate(up ? beside : alone)
        NSLayoutConstraint.activate(up ? alone : beside)
        back.isHidden = up
        count.isHidden = up
        menu.isHidden = up
        over.isHidden = up
        field.leftView?.frame.size.width = up ? 16 : Look.touch
        if !up { offers.isHidden = true; asked += 1 }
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
        if !small { back.alpha = can ? 1 : 0.4 }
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
        front.deaths = 0
        shrink(false, moving: false)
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
        front.deaths = 0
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
        typed = ""
        lift(true)
        offer()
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

    // MARK: What is offered while one types

    /// Asked beside the screen's work, and answered only if nothing more was typed since.
    private func offer() {
        asked += 1
        let now = asked, text = field.text ?? "", before = typed
        typed = text
        guard field.markedTextRange == nil else { offers.isHidden = true; return }
        // Before a letter, or with the address as it was: the pages last seen, then your sites.
        let fresh = text.trimmingCharacters(in: .whitespaces).isEmpty || (text == url?.absoluteString && before.isEmpty)
        // The rest of an address is put after one more letter at the end; not after a paste, or a letter taken back.
        let grown = !fresh && text.count == before.count + 1 && text.hasPrefix(before) && field.selectedTextRange?.end == field.endOfDocument
        let open = tabs.enumerated().filter { $0.element !== front && $0.element.secret == front.secret && $0.element.url != nil }
        let known = open.map { ["id": $0.offset, "url": $0.element.url!.absoluteString, "title": $0.element.name] as [String: Any] }
        let tabs = tabs
        if fresh { typed = "" }
        Core.later("suggest", ["text": fresh ? "" : text, "tabs": known, "here": url?.absoluteString ?? ""]) { $0 } then: { [weak self] said in
            guard let self, self.asked == now, self.field.isFirstResponder else { return }
            var said = said, whole: String?
            if fresh {
                var hits = said["hits"] as? [[String: Any]] ?? []
                let there = Set(hits.compactMap { $0["url"] as? String } + [self.url?.absoluteString ?? ""])
                hits += (Core.ask("tiles")["tiles"] as? [[String: Any]] ?? []).filter { !there.contains($0["url"] as? String ?? "") }.prefix(6).map { site -> [String: Any] in
                    let whole = site["url"] as? String ?? "", bare = whole.components(separatedBy: "://").last ?? whole
                    return site.merging(["kind": "bookmark", "bare": bare.hasSuffix("/") ? String(bare.dropLast()) : bare]) { $1 }
                }
                said["hits"] = hits
            }
            if grown, let rest = said["whole"] as? String, rest.count > text.count { self.finish(text, rest); whole = rest }
            self.offers.show(said, text, whole: whole != nil) { pick in
                self.stopEditing()
                switch pick {
                case .tab(let n) where tabs.indices.contains(n) && self.tabs.contains { $0 === tabs[n] }:
                    let was = self.front!
                    self.bring(tabs[n])
                    if was.blank { self.close(was) }   // it was only opened to find this
                case .page(let url): self.load(url)
                default: break
                }
            }
        }
    }

    private func finish(_ text: String, _ whole: String) {
        field.text = text + whole.dropFirst(text.count)
        if let from = field.position(from: field.beginningOfDocument, offset: (text as NSString).length) { field.selectedTextRange = field.textRange(from: from, to: field.endOfDocument) }
    }

    // MARK: The menu, and where it leads

    @objc private func held(_ press: UILongPressGestureRecognizer) {
        guard press.state == .began else { return }
        UIImpactFeedbackGenerator(style: .medium).impactOccurred()
        showMenu()
    }

    func showMenu() {
        stopEditing()
        shrink(false, moving: false)
        if presentedViewController == nil { present(Menu(self), animated: true) }
    }

    func show(_ kind: Shelf.Kind) {
        let book = Book(rootViewController: Shelf(self, kind))
        present(book, animated: true)
    }

    func showSettings() { Settings(self).open(over: self) }

    func showPasswords() { Settings(self).openVault(over: self) }

    func showAiChat() {
        let book = Book(rootViewController: AiChat(self))
        present(book, animated: true)
    }

    func pageText(_ then: @escaping (String, String, String) -> Void) {
        let fallbackTitle = front.title
        let fallbackUrl = front.url?.absoluteString ?? ""
        guard let view = page, !fallbackUrl.isEmpty else {
            return then(fallbackTitle, fallbackUrl, "")
        }
        let js = "JSON.stringify({title:document.title,url:location.href,text:(document.body&&document.body.innerText||'').slice(0,24000)})"
        view.evaluateJavaScript(js) { res, _ in
            if let str = res as? String,
               let data = str.data(using: .utf8),
               let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] {
                let title = (obj["title"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? fallbackTitle
                let url = (obj["url"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? fallbackUrl
                let text = obj["text"] as? String ?? ""
                then(title, url, text)
            } else {
                then(fallbackTitle, fallbackUrl, "")
            }
        }
    }

    func note(_ text: String) {
        let top = presentedViewController.map { ($0 as? UINavigationController)?.topViewController ?? $0 }
        if let top, !(top is UIAlertController), !top.isBeingDismissed { return Note.show(text, in: top.view, above: top.view.safeAreaLayoutGuide.bottomAnchor) }
        Note.show(text, in: view, above: onTop ? bar.bottomAnchor : bar.topAnchor, below: onTop)
    }

    func bookmark(_ on: Bool) {
        guard let url else { return }
        _ = Core.ask("bookmark", ["url": url.absoluteString, "title": front.name, "on": on])
        newTab.fill()
        note(on ? Core.word("Bookmarked") : Core.word("Bookmark removed"))
    }

    func addTile(_ url: String, _ title: String) {
        if let no = Core.ask("add tile", ["text": url, "title": title])["no"] as? String { note(no) }
        newTab.fill()
    }

    func share() {
        guard let url else { return }
        let sheet = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = menu
        present(sheet, animated: true)
    }

    func find() { page?.findInteraction?.presentFindNavigator(showingReplace: false) }

    /// The article alone; asked again, the page as it was.
    func read() {
        guard let tab = front, let view = page else { return }
        if tab.reading { view.reload(); return }
        view.evaluateJavaScript("var readerLook = 'system';\n" + (Core.ask("reader")["text"] as? String ?? "")) { [weak self] said, _ in
            tab.reading = said as? String == "read"
            if !tab.reading { self?.note(Core.word("This page has no article to read.")) }
        }
    }

    /// One of the two switches of the site in front; how it stands after.
    func turn(_ what: String, _ on: Bool) -> Bool {
        guard let at = url?.absoluteString else { return !on }
        if what == "dusk", on, prefs["dusk"] as? Bool != true { note(Core.word("Turn on Darken pages in Settings › Appearance")); return false }
        if what == "shield", on, prefs["shield"] as? Bool != true { set("shield", true) }   // off everywhere: the one press means it
        _ = Core.ask("set site", ["url": at, "what": what, "on": on])
        prefs = Core.ask("settings")
        if what == "shield" { settled("shield") } else {
            for tab in tabs { dusk(tab) }
            if on, !dark { note(Core.word("In dark mode, pages with no dark look of their own are darkened")) }
        }
        return on
    }

    /// Darkens a light page at night, as the desktop does: not one that is dark by itself, or whose site is left alone.
    private func dusk(_ tab: Tab) {
        guard let view = tab.view, tab.shown, !tab.reading, let at = tab.url?.absoluteString else { return }
        let on = dark && Core.ask("site", ["url": at])["dusk"] as? Bool == true
        guard on || tab.dusky else { return }
        tab.dusky = on
        view.evaluateJavaScript("window.__searchDusk && (__searchDusk(false), \(on) && __searchDusk(true))")
    }

    // MARK: History and what else is kept

    /// The site's picture and the visit. Nothing of a private tab.
    private func visited(_ tab: Tab) {
        // Its title can come after the page is whole; the visit waits for it, a moment.
        tab.owed = (tab.view?.title ?? "").isEmpty && !tab.owed
        if tab.owed { return DispatchQueue.main.asyncAfter(deadline: .now() + 2) { [weak self, weak tab] in if let tab, tab.owed { self?.visited(tab) } } }
        guard !tab.secret, let url = tab.view?.url, url.scheme == "http" || url.scheme == "https" else { return }
        Core.later("visit", ["url": url.absoluteString, "title": tab.view?.title ?? ""]) { _ in } then: { _ in }
    }

    func forget(_ what: [String: Any], _ then: @escaping () -> Void) {
        Core.later("forget", what) { _ in Core.ask("bookmarks", ["text": ""])["pages"] as? [[String: Any]] ?? [] } then: { [weak self] marks in
            let stay = marks.compactMap { $0["url"] as? String } + (self?.tabs.compactMap { $0.secret ? nil : $0.url?.absoluteString } ?? [])
            if what["url"] == nil { Icons.clear(but: stay.compactMap { Core.ask("host", ["url": $0])["text"] as? String }) }
            then()
        }
    }

    func clearData(_ then: @escaping () -> Void) {
        WKWebsiteDataStore.default().removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast, completionHandler: then)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        switch message.name {
        case "proof": heard.append("\(message.body)")
        case "searchForms": if let view = message.webView, let tab = tab(view) { vault.onFormMessage(tab, message) }
        case "searchPasskey": if let view = message.webView, let tab = tab(view) { passkeys.hear(tab, message) }
        case "ready": if let view = message.webView, let tab = tab(view) { dusk(tab); Ease.dress(view) }
        default:
            guard message.frameInfo.isMainFrame, let view = message.webView, let tab = tab(view), !tab.secret,
                  let said = (message.body as? String).flatMap({ try? JSONSerialization.jsonObject(with: Data($0.utf8)) }) as? [String: Any],
                  let icon = said["icon"] as? String, let data = Data(base64Encoded: icon) else { return }
            Icons.keep(data, Core.ask("host", ["url": message.frameInfo.request.url?.absoluteString ?? ""])["text"] as? String ?? "")
        }
    }

    private func tab(_ view: WKWebView) -> Tab? { tabs.first { $0.view === view } }

    // WebKit gives the address of a page on its way as the view's own while the page before still shows. One a page
    // sent us to is not named until it is here, or a page could go by the name of a site that never answers.
    func webView(_ view: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        guard let tab = tab(view) else { return }
        tab.starting = navigation
        guard tab.shown, tab.lost == nil else { return }
        let asked = tab.asked != nil && tab.asked === navigation
        guard let to = asked ? view.url : view.backForwardList.currentItem?.url else { return }
        tab.url = to
        if tab === front, !field.isFirstResponder { name() }
    }

    // Shown once the first of it is here: until then it is an empty white, over a dark app too.
    func webView(_ view: WKWebView, didCommit navigation: WKNavigation!) {
        guard let tab = tab(view) else { return }
        passkeys.gone(tab)   // another page, not a step within the one
        (tab.shown, tab.lost, tab.died, tab.reading, tab.dusky, tab.starting) = (true, nil, false, false, false, nil)
        if let here = view.url, here.absoluteString != "about:blank" { tab.url = here }
        if tab === front { shrink(false) }
        if tab === front { render() }
    }

    // Nothing of it came: the card says why. A download, or one that another took the place of, is not a failure.
    func webView(_ view: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        let why = error as NSError
        if let tab = tab(view), tab.starting === navigation {
            tab.starting = nil
            // It became a download, or was stopped: the page there was is still the one here.
            if tab.shown, tab.lost == nil, let here = view.backForwardList.currentItem?.url { tab.url = here; if tab === front, !field.isFirstResponder { name() } }
        }
        guard let tab = tab(view), why.code != NSURLErrorCancelled, !(why.domain == "WebKitErrorDomain" && why.code == 102) else { return }
        tab.lost = why.userInfo[NSURLErrorFailingURLErrorKey] as? URL ?? tab.url
        tab.url = tab.lost
        tab.title = ""
        tab.why = Core.word("The page couldn't open: {why}").replacingOccurrences(of: "{why}", with: "\u{2068}\(why.localizedDescription)\u{2069}")   // kept apart: it may read the other way
        guard tab === front else { return }
        render()
        if grid.isHidden { UIAccessibility.post(notification: .screenChanged, argument: said) }
    }

    func webView(_ view: WKWebView, didFinish navigation: WKNavigation!) {
        guard let tab = tab(view) else { return }
        dusk(tab)   // again, now that all its styles are here
        visited(tab)
        vault.movedOn(tab)
    }

    /// A page that stops is opened again by itself, twice; the third time in a row it is said.
    func webViewWebContentProcessDidTerminate(_ view: WKWebView) {
        guard let tab = tab(view) else { return }
        passkeys.gone(tab)
        tab.deaths = Date.now.timeIntervalSince(tab.fell) > 60 ? 1 : tab.deaths + 1
        tab.fell = .now
        tab.starting = nil
        guard tab === front else { return drop(tab) }   // one behind opens again when it is looked at
        if tab.deaths < 3 { view.reload() } else { tab.died = true; render() }
    }

    // What the app has no page for is kept as a file, and what another app is for is given to it.
    func webView(_ view: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        if action.shouldPerformDownload { return decisionHandler(.download) }
        let scheme = action.request.url?.scheme?.lowercased() ?? ""
        guard !scheme.isEmpty, !["http", "https", "about", "data", "blob", "javascript", "file"].contains(scheme) else { return decisionHandler(.allow) }
        decisionHandler(.cancel)
        if action.navigationType == .linkActivated, let url = action.request.url { UIApplication.shared.open(url) }
    }

    func webView(_ view: WKWebView, decidePolicyFor answer: WKNavigationResponse, decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void) {
        let said = (answer.response as? HTTPURLResponse)?.value(forHTTPHeaderField: "Content-Disposition") ?? ""
        decisionHandler(!answer.canShowMIMEType || said.lowercased().hasPrefix("attachment") ? .download : .allow)
    }

    func webView(_ view: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) { take(download, view) }
    func webView(_ view: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) { take(download, view) }

    private func take(_ download: WKDownload, _ view: WKWebView) {
        guard let tab = tab(view) else { return Downloads.shared.take(download, secret: false) }
        Downloads.shared.take(download, secret: tab.secret)
        // Back to the page there was; a tab that was only for the file is not needed.
        if tab.shown { tab.url = view.backForwardList.currentItem?.url ?? view.url ?? tab.url; if tab === front { name() } }
        else if tab.child { close(tab) }
        else { drop(tab); tab.url = nil; if tab === front { render() } }
    }

    // What a page asks and says. One at a time: while something else is open it is answered as if put away.
    private func box(_ view: WKWebView, _ text: String, _ frame: WKFrameInfo, _ answers: (UIAlertController) -> Void) -> Bool {
        guard tab(view) === front, presentedViewController == nil, view.window != nil else { return false }
        let box = UIAlertController(title: frame.securityOrigin.host, message: text, preferredStyle: .alert)
        answers(box)
        present(box, animated: true)
        return true
    }

    func webView(_ view: WKWebView, runJavaScriptAlertPanelWithMessage text: String, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping () -> Void) {
        if !box(view, text, frame, { $0.addAction(UIAlertAction(title: Core.word("OK"), style: .default) { _ in completionHandler() }) }) { completionHandler() }
    }

    func webView(_ view: WKWebView, runJavaScriptConfirmPanelWithMessage text: String, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping (Bool) -> Void) {
        let asked = box(view, text, frame) {
            $0.addAction(UIAlertAction(title: Core.word("Cancel"), style: .cancel) { _ in completionHandler(false) })
            $0.addAction(UIAlertAction(title: Core.word("OK"), style: .default) { _ in completionHandler(true) })
        }
        if !asked { completionHandler(false) }
    }

    func webView(_ view: WKWebView, runJavaScriptTextInputPanelWithPrompt text: String, defaultText: String?, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping (String?) -> Void) {
        let asked = box(view, text, frame) { box in
            box.addTextField { $0.text = defaultText }
            box.addAction(UIAlertAction(title: Core.word("Cancel"), style: .cancel) { _ in completionHandler(nil) })
            box.addAction(UIAlertAction(title: Core.word("OK"), style: .default) { [weak box] _ in completionHandler(box?.textFields?.first?.text ?? "") })
        }
        if !asked { completionHandler(nil) }
    }

    func webView(_ view: WKWebView, contextMenuConfigurationForElement element: WKContextMenuElementInfo, completionHandler: @escaping (UIContextMenuConfiguration?) -> Void) {
        guard let url = element.linkURL, url.scheme == "http" || url.scheme == "https", let from = tab(view) else { return completionHandler(nil) }
        completionHandler(UIContextMenuConfiguration(identifier: nil, previewProvider: nil) { given in
            var mine = [UIAction(title: Core.word("Open in a private tab")) { [weak self] _ in self?.open(url, secret: true) },
                        UIAction(title: Core.word("Download linked file"), image: Look.downloads) { _ in Downloads.shared.fetch(url, secret: from.secret, from: view) }]
            if !from.secret { mine.insert(UIAction(title: Core.word("Open in a new tab")) { [weak self] _ in self?.open(url, secret: false) }, at: 0) }
            return UIMenu(children: mine + given)
        })
    }

    // A link that asks for a window of its own gets a tab, beside the one it is in and as private as it.
    func webView(_ view: WKWebView, createWebViewWith setup: WKWebViewConfiguration, for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        guard let from = tab(view), let at = tabs.firstIndex(where: { $0 === from }) else { return nil }
        let tab = Tab(secret: from.secret)
        tab.child = true
        tab.group = from.group   // beside the page that opened it, and in its group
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

// MARK: Groups of tabs

extension Screen {
    /// What a card's menu or a group's heading asked. Every change is written a moment later, as tabs are.
    func group(_ act: GroupAct) {
        switch act {
        case .new(let tab, let asking):
            let mine = groups.filter { $0.secret == tab.secret }
            let used = Set(mine.map(\.colour))
            let colour = (1..<TabGroup.colours.count).first { !used.contains($0) } ?? 1 + mine.count % (TabGroup.colours.count - 1)
            let id = (groups.map(\.id) + tabs.map(\.group)).max().map { $0 + 1 } ?? 1
            let group = TabGroup(id: id, secret: tab.secret, name: Core.fill("Group {n}", ["n": "\(mine.count + 1)"]), colour: colour)
            groups.append(group)
            tab.group = id
            if asking { self.group(.rename(group, nil)) }
        case .join(let tab, let group):
            tab.group = group.id
            // Beside the others of its group, so that they stay together.
            if let at = tabs.firstIndex(where: { $0 === tab }), let last = tabs.lastIndex(where: { $0 !== tab && $0.group == group.id && $0.secret == group.secret }) {
                tabs.remove(at: at)
                tabs.insert(tab, at: last < at ? last + 1 : last)
            }
            group.folded = false
        case .leave(let tab): tab.group = 0
        case .rename(let group, let name?):
            let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
            if !name.isEmpty { group.name = name }
        case .rename(let group, nil):
            ask(Core.word("Rename Group"), fields: [{ field in
                field.text = group.name
                field.placeholder = Core.word("Group name")
                field.clearButtonMode = .whileEditing
                field.autocapitalizationType = .sentences
            }], yes: Core.word("Save")) { [weak self] said in self?.group(.rename(group, said.first ?? "")) }
        case .paint(let group, let n): group.colour = min(max(0, n), TabGroup.colours.count - 1)
        case .fold(let group): group.folded.toggle()
        case .ungroup(let group): for tab in tabs where tab.group == group.id && tab.secret == group.secret { tab.group = 0 }
        case .close(let group):
            for tab in tabs.filter({ $0.group == group.id && $0.secret == group.secret }) { close(tab) }
        case .open(let group):
            let tab = Tab(secret: group.secret)
            tab.group = group.id
            group.folded = false
            tabs.insert(tab, at: (tabs.lastIndex { $0.group == group.id && $0.secret == group.secret } ?? tabs.count - 1) + 1)
            bring(tab)
            showGrid(false)
        }
        groups.removeAll { group in !tabs.contains { $0.group == group.id && $0.secret == group.secret } }
        soon()
        if !grid.isHidden { grid.fill(moving: true) }
    }
}

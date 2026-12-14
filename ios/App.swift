import UIKit
import WebKit

/// The Rust core, which every Antarjāla shares: core/src/phone.rs lists what it answers.
enum Core {
    static func ask(_ op: String, _ with: [String: String] = [:]) -> [String: Any] {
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
}

/// One screen: the page, and the bar below it: Back, and the site's name or, once tapped, its address.
/// The same as android/app/src/main/java/antarjala/phone/MainActivity.kt.
final class Screen: UIViewController, WKNavigationDelegate, WKScriptMessageHandler, UITextFieldDelegate, UIGestureRecognizerDelegate {
    private(set) var page: WKWebView!
    let field = UITextField()
    let back = UIButton(type: .system)
    let reload = UIButton(type: .system)
    private let bar = UIView()
    private var resting: NSLayoutConstraint!, lifted: NSLayoutConstraint!
    private(set) var url: URL?   // kept here: WebKit forgets it when the page's process dies
    private(set) var heard: [String] = []
    private(set) var filter: WKContentRuleList?
    private var held: URL?
    private var settled = false
    private var watching: [NSKeyValueObservation] = []

    override func viewDidLoad() {
        super.viewDidLoad()
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("antarjala")
        _ = Core.ask("open", ["dir": dir.path, "lang": Locale.preferredLanguages.first ?? "en"])

        let scripts = Core.ask("page")
        let setup = WKWebViewConfiguration()
        setup.allowsInlineMediaPlayback = true
        setup.userContentController.add(self, name: "proof")
        for (name, topOnly) in [("bridge", false), ("page", true)] {
            let script = WKUserScript(source: scripts[name] as? String ?? "", injectionTime: .atDocumentStart, forMainFrameOnly: topOnly)
            setup.userContentController.addUserScript(script)
        }
        page = WKWebView(frame: .zero, configuration: setup)
        page.navigationDelegate = self
        page.allowsBackForwardNavigationGestures = true
        watching = [page.observe(\.url) { [weak self] page, _ in
            MainActor.assumeIsolated {
                guard let self, let to = page.url else { return }
                self.url = to
                if !self.field.isFirstResponder { self.name() }
            }
        }, page.observe(\.canGoBack, options: .initial) { [weak self] page, _ in
            MainActor.assumeIsolated {
                self?.back.isEnabled = page.canGoBack
                self?.back.alpha = page.canGoBack ? 1 : 0.4
            }
        }]
        build()

        // A page waits for the ad blocker; one that could not be made is said so, and pages load without it.
        WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "shield", encodedContentRuleList: scripts["shield"] as? String ?? "") { [weak self] made, why in
            guard let self else { return }
            if let made { self.page.configuration.userContentController.add(made) } else { NSLog("No ad blocking: %@", "\(String(describing: why))") }
            self.filter = made
            self.settled = true
            if let held = self.held { self.page.load(URLRequest(url: held)) }
        }
        #if SELFTEST
        Script.start(self)
        #endif
    }

    /// The desktop's greys (src/view.rs, `pal`).
    private static func grey(_ light: CGFloat, _ dark: CGFloat) -> UIColor {
        UIColor { UIColor(white: ($0.userInterfaceStyle == .dark ? dark : light) / 255, alpha: 1) }
    }

    private func build() {
        let ground = Self.grey(0xff, 0x1c), ink = Self.grey(0x17, 0xed), wash = Self.grey(0xe7, 0x2d), frame = Self.grey(0xf4, 0x13)
        view.backgroundColor = frame
        bar.backgroundColor = frame
        page.isHidden = true   // until it has something to show: an empty one is white, at night too

        // The page is a card, as on the desktop: round where it meets the bar, with a line one pixel fine around it.
        let card = Card(line: Self.grey(0xe8, 0x33))
        card.backgroundColor = ground
        card.clipsToBounds = true
        card.layer.cornerRadius = 16
        card.layer.maskedCorners = [.layerMinXMaxYCorner, .layerMaxXMaxYCorner]

        // The desktop's arrow: 24 to see, 44 to touch, and mirrored where the language is.
        let arrow = UIGraphicsImageRenderer(size: CGSize(width: 24, height: 24)).image { _ in
            let path = UIBezierPath()
            path.move(to: CGPoint(x: 15, y: 5.25))
            path.addLine(to: CGPoint(x: 8.25, y: 12))
            path.addLine(to: CGPoint(x: 15, y: 18.75))
            path.lineWidth = 1.5
            path.lineCapStyle = .round
            path.lineJoinStyle = .round
            path.stroke()
        }
        back.setImage(arrow.withRenderingMode(.alwaysTemplate).imageFlippedForRightToLeftLayoutDirection(), for: .normal)
        back.tintColor = ink
        back.accessibilityLabel = Core.word("Back")
        back.addAction(UIAction { [weak self] _ in _ = self?.page.goBack() }, for: .touchUpInside)

        field.delegate = self
        field.backgroundColor = wash
        field.textColor = ink
        field.font = .preferredFont(forTextStyle: .body)
        field.adjustsFontForContentSizeCategory = true
        field.maximumContentSizeCategory = .extraExtraExtraLarge   // 23, about 1.3 times: the bar has one line
        field.attributedPlaceholder = NSAttributedString(string: Core.word("Search or enter address"), attributes: [.foregroundColor: Self.grey(0x5c, 0xa6)])
        field.textAlignment = .center
        field.layer.cornerRadius = 16
        field.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 16, height: 1))
        field.rightView = UIView(frame: CGRect(x: 0, y: 0, width: 16, height: 1))
        field.leftViewMode = .always
        field.rightViewMode = .always
        field.keyboardType = .webSearch
        field.returnKeyType = .go
        field.autocapitalizationType = .none
        field.autocorrectionType = .no
        field.spellCheckingType = .no

        reload.setTitle(Core.word("Reload"), for: .normal)
        reload.setTitleColor(ink, for: .normal)
        reload.backgroundColor = wash
        reload.layer.cornerRadius = 16
        reload.contentEdgeInsets = UIEdgeInsets(top: 0, left: 24, bottom: 0, right: 24)
        reload.isHidden = true
        reload.addAction(UIAction { [weak self] _ in self?.again() }, for: .touchUpInside)

        // A press on the page ends the editing of the address, and is still the page's.
        let press = UITapGestureRecognizer(target: self, action: #selector(stopEditing))
        press.cancelsTouchesInView = false
        press.delegate = self
        page.addGestureRecognizer(press)

        for (part, home) in [(card, view!), (bar, view!), (page!, card), (reload, card), (back, bar), (field, bar)] as [(UIView, UIView)] {
            part.translatesAutoresizingMaskIntoConstraints = false
            home.addSubview(part)
        }
        // The keyboard lifts the bar over a page that keeps its size, and only for the address. For a field of its
        // own the page makes room by itself, as WebKit does, and the bar stays under the keyboard.
        let safe = view.safeAreaLayoutGuide
        resting = bar.bottomAnchor.constraint(equalTo: safe.bottomAnchor)
        lifted = bar.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor)
        NSLayoutConstraint.activate([
            card.topAnchor.constraint(equalTo: safe.topAnchor),
            card.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            card.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            card.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -56),
            page.topAnchor.constraint(equalTo: card.topAnchor),
            page.leadingAnchor.constraint(equalTo: card.leadingAnchor),
            page.trailingAnchor.constraint(equalTo: card.trailingAnchor),
            page.bottomAnchor.constraint(equalTo: card.bottomAnchor),
            bar.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            bar.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            bar.heightAnchor.constraint(equalToConstant: 56),
            resting,
            back.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 8),
            back.centerYAnchor.constraint(equalTo: bar.centerYAnchor),
            back.widthAnchor.constraint(equalToConstant: 44),
            back.heightAnchor.constraint(equalToConstant: 44),
            field.leadingAnchor.constraint(equalTo: back.trailingAnchor, constant: 8),
            field.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
            field.centerYAnchor.constraint(equalTo: bar.centerYAnchor),
            field.heightAnchor.constraint(equalToConstant: 44),
            reload.centerXAnchor.constraint(equalTo: card.centerXAnchor),
            reload.centerYAnchor.constraint(equalTo: card.centerYAnchor),
            reload.heightAnchor.constraint(greaterThanOrEqualToConstant: 48),
        ])
    }

    private func lift(_ up: Bool) {
        (up ? resting : lifted).isActive = false
        (up ? lifted : resting).isActive = true
        UIView.animate(withDuration: 0.25) { self.view.layoutIfNeeded() }
    }

    func gestureRecognizer(_ one: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    @objc func stopEditing() { field.resignFirstResponder() }

    func load(_ to: URL) {
        reload.isHidden = true
        if settled { page.load(URLRequest(url: to)) } else { held = to }
    }

    func again() {
        reload.isHidden = true
        page.reload()
    }

    /// For the test: the ad blocker off and on.
    func shield(_ on: Bool) {
        page.configuration.userContentController.removeAllContentRuleLists()
        if on, let filter { page.configuration.userContentController.add(filter) }
        page.reload()
    }

    /// The site's name, or the whole address while it is being edited.
    private func name() {
        let editing = field.isFirstResponder
        field.textAlignment = editing ? .natural : .center
        field.text = url.flatMap { Core.ask(editing ? "editable" : "host", ["url": $0.absoluteString])["text"] as? String } ?? ""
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

    // Shown once the first of it is here: until then it is an empty white, over a dark app too.
    func webView(_ view: WKWebView, didCommit navigation: WKNavigation!) { view.isHidden = false }

    func webViewWebContentProcessDidTerminate(_ view: WKWebView) { reload.isHidden = false }
}

/// The page's card. Its line is a layer's, which does not follow light and dark by itself.
private final class Card: UIView {
    private let colour: UIColor

    init(line: UIColor) { colour = line; super.init(frame: .zero) }
    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        layer.borderWidth = 1 / traitCollection.displayScale
        layer.borderColor = colour.resolvedColor(with: traitCollection).cgColor
    }

    override func traitCollectionDidChange(_ before: UITraitCollection?) {
        super.traitCollectionDidChange(before)
        setNeedsLayout()
    }
}

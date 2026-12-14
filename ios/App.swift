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

/// One screen: the page, and the bar below it, which is the site's name or, once tapped, its address.
/// The same as android/app/src/main/java/antarjala/phone/MainActivity.kt.
final class Screen: UIViewController, WKNavigationDelegate, WKScriptMessageHandler, UITextFieldDelegate, UIGestureRecognizerDelegate {
    private(set) var page: WKWebView!
    let field = UITextField()
    let reload = UIButton(type: .system)
    private(set) var heard: [String] = []
    private(set) var filter: WKContentRuleList?
    private var held: URL?
    private var settled = false
    private var watching: NSKeyValueObservation?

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
        watching = page.observe(\.url) { [weak self] _, _ in
            MainActor.assumeIsolated { if self?.field.isFirstResponder == false { self?.name() } }
        }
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
        let ground = Self.grey(0xff, 0x1c), ink = Self.grey(0x17, 0xed), wash = Self.grey(0xe7, 0x2d)
        view.backgroundColor = ground
        page.underPageBackgroundColor = ground
        page.isOpaque = false   // or it is white before the first page, at night too
        page.backgroundColor = ground

        field.delegate = self
        field.backgroundColor = wash
        field.textColor = ink
        field.font = .preferredFont(forTextStyle: .body)
        field.adjustsFontForContentSizeCategory = true
        field.attributedPlaceholder = NSAttributedString(string: Core.word("Search or enter address"), attributes: [.foregroundColor: Self.grey(0x5c, 0xa6)])
        field.textAlignment = .center
        field.layer.cornerRadius = 24
        field.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 20, height: 1))
        field.rightView = UIView(frame: CGRect(x: 0, y: 0, width: 20, height: 1))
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
        reload.layer.cornerRadius = 24
        reload.contentEdgeInsets = UIEdgeInsets(top: 0, left: 24, bottom: 0, right: 24)
        reload.isHidden = true
        reload.addAction(UIAction { [weak self] _ in self?.again() }, for: .touchUpInside)

        // A press on the page ends the editing of the address, and is still the page's.
        let press = UITapGestureRecognizer(target: self, action: #selector(stopEditing))
        press.cancelsTouchesInView = false
        press.delegate = self
        page.addGestureRecognizer(press)

        for part in [page!, field, reload] {
            part.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(part)
        }
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            page.topAnchor.constraint(equalTo: safe.topAnchor),
            page.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            page.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            page.bottomAnchor.constraint(equalTo: field.topAnchor, constant: -8),
            field.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 12),
            field.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -12),
            field.heightAnchor.constraint(greaterThanOrEqualToConstant: 48),
            field.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor, constant: -8),
            reload.centerXAnchor.constraint(equalTo: page.centerXAnchor),
            reload.centerYAnchor.constraint(equalTo: page.centerYAnchor),
            reload.heightAnchor.constraint(greaterThanOrEqualToConstant: 48),
        ])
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
        field.text = page.url.flatMap { Core.ask(editing ? "editable" : "host", ["url": $0.absoluteString])["text"] as? String } ?? ""
    }

    func textFieldDidBeginEditing(_ field: UITextField) {
        name()
        // Once the touch that began the editing is over, or it would put the caret where it landed.
        DispatchQueue.main.async { field.selectAll(nil) }
    }

    func textFieldDidEndEditing(_ field: UITextField) { name() }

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

    func webViewWebContentProcessDidTerminate(_ view: WKWebView) { reload.isHidden = false }
}

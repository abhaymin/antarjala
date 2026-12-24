import UIKit
import WebKit

/// Passkeys kept in Bitwarden: shared/passkeys.js asks, the core decides and signs (core/src/passkey.rs), and here
/// the person is asked. Nothing a page says is believed: who it is, WebKit says of the very frame that wrote, and the
/// page is only answered where its own `location` says the same. As android's Passkeys.kt.
@MainActor
final class Passkeys {
    final class Asked {
        let tab: Tab, n: Int, kind: String, origin: String, options: Any
        var fail = "NotAllowedError", busy = true
        var card: Card?
        init(_ tab: Tab, _ n: Int, _ kind: String, _ origin: String, _ options: Any) {
            (self.tab, self.n, self.kind, self.origin, self.options) = (tab, n, kind, origin, options)
        }
    }

    private unowned let app: Screen
    private var code: (tab: Tab, text: String, origin: String)?
    private var now: Asked?

    init(_ app: Screen) { self.app = app }

    private var free: Bool { !(app.prefs["passkey_password"] as? Bool ?? true) }

    /// What a page's passkey script says. A frame's is not heard.
    func hear(_ tab: Tab, _ message: WKScriptMessage) {
        guard let origin = Vault.origin(message), let raw = message.body as? String,
              let m = (try? JSONSerialization.jsonObject(with: Data(raw.utf8))) as? [String: Any],
              let n = (m["id"] as? NSNumber)?.intValue else { return }
        switch m["kind"] as? String {
        case "hello":
            let one = UUID().uuidString
            code = (tab, one, origin)
            tell(tab, origin, n, ["send": one])
        // Once it is being saved it is done; the page just hears no more of it.
        case "cancel": if let now, now.tab === tab, now.n == n { gone(tab) }
        case let kind? where kind == "create" || kind == "get":
            guard let one = code, one.tab === tab, one.origin == origin, one.text == m["code"] as? String else { return }
            code = nil
            let ask = Asked(tab, n, kind, origin, m["options"] ?? [String: Any]())
            // Only a page in front asks, and not while another's is being answered.
            guard app.prefs["passwords"] as? String == "bitwarden", now?.busy != true else { return refuse(ask, ask.fail) }
            decline()
            guard app.reads(tab) else { return refuse(ask, ask.fail) }
            now = ask
            look(ask)
        default: break
        }
    }

    /// The person's no, or the page is no longer the one in front.
    func decline() {
        guard let ask = now else { return }
        put(ask)
        refuse(ask, ask.fail)
    }

    /// The page went, or gave up.
    func gone(_ tab: Tab) {
        if code?.tab === tab { code = nil }
        if let now, now.tab === tab { put(now) }
    }

    private func put(_ ask: Asked) {
        now = nil
        ask.card?.away()
    }

    private func tell(_ tab: Tab, _ origin: String, _ n: Int, _ said: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: said) else { return }
        app.vault.run(tab, at: origin, "window.__searchPasskey && window.__searchPasskey(\(n), \(String(decoding: data, as: UTF8.self)))", in: .page)
    }

    private func refuse(_ ask: Asked, _ name: String) {
        let why = name == "InvalidStateError" ? "There is a passkey for this account already." : "The request was not allowed."
        tell(ask.tab, ask.origin, ask.n, ["error": ["name": name, "message": why]])
    }

    private func core(_ ask: Asked, _ op: String, _ with: [String: Any], _ then: @escaping ([String: Any]) -> Void) {
        ask.busy = true
        Core.later(op, with, { $0 }) { [weak self] said in
            guard self?.now === ask else { return }
            ask.busy = false
            then(said)
        }
    }

    private func about(_ ask: Asked, _ more: [String: Any] = [:]) -> [String: Any] {
        var with: [String: Any] = ["kind": ask.kind, "url": ask.origin + "/", "options": ask.options, "free": free]
        if free, let key = app.vault.passkeyKey { with["key"] = key }
        return with.merging(more) { $1 }
    }

    private func look(_ ask: Asked) {
        core(ask, "passkey_ask", about(ask)) { [weak self] said in
            guard let self else { return }
            if said["error"] != nil || said["text"] == nil {
                self.put(ask)
                if said["error"] is [String: Any] { self.tell(ask.tab, ask.origin, ask.n, said) } else { self.refuse(ask, ask.fail) }
                return
            }
            if ask.card == nil, !self.app.reads(ask.tab) { return self.decline() }
            ask.fail = said["fail"] as? String ?? ask.fail
            if let card = ask.card { return card.show(said) }
            let card = Card(self.app, said)
            ask.card = card
            card.onLeave = { [weak self, weak ask] in if let ask, self?.now === ask { self?.decline() } }
            card.onPassword = { [weak self, weak ask] in if let ask { self?.unlock(ask, $0) } }
            card.onChoice = { [weak self, weak ask] in if let ask, !ask.busy { self?.yes(ask, $0) } }
            self.app.stopEditing()
            self.app.present(card, animated: true)
        }
    }

    private func unlock(_ ask: Asked, _ password: String) {
        guard !ask.busy else { return }
        ask.card?.say(Core.word("Checking…"))
        core(ask, "vault_unlock", ["keeper": "bitwarden", "password": password]) { [weak self] said in
            if said["ok"] as? Bool == true { self?.app.vault.opened(); self?.look(ask) }
            else { ask.card?.say("Bitwarden: \(said["error"] as? String ?? "")") }
        }
    }

    private func yes(_ ask: Asked, _ choice: String) {
        core(ask, "passkey_answer", about(ask, ["choice": choice])) { [weak self] said in
            guard let self else { return }
            let no = said["error"] as? [String: Any]
            if said["ok"] != nil {
                self.put(ask)
                self.tell(ask.tab, ask.origin, ask.n, said)
                if ask.kind == "create" { self.app.note(Core.fill("Saved to {name}", ["name": "Bitwarden"])) }
            } else if no?["message"] as? String == "locked" {
                self.look(ask)   // locked meanwhile, or the master password is wanted after all
            } else {
                self.put(ask)
                self.refuse(ask, no?["name"] as? String ?? ask.fail)
                self.app.note("Bitwarden: \(no?["message"] as? String ?? said["error"] as? String ?? "")")
            }
        }
    }

    /// The question over the page; what it says changes as it goes on.
    final class Card: UIViewController, UITextFieldDelegate, UIGestureRecognizerDelegate {
        var onLeave: () -> Void = {}, onPassword: (String) -> Void = { _ in }, onChoice: (String) -> Void = { _ in }
        let box = UITextField()
        private let heading = UILabel(), note = UILabel(), sheet = UIView(), room = UIScrollView()
        private let all = UIStackView(), accounts = UIStackView(), ends = UIStackView()
        private var first: [String: Any]
        var asks: String { heading.text ?? "" }
        var says: String { note.text ?? "" }

        init(_ app: Screen, _ said: [String: Any]) {
            first = said
            super.init(nibName: nil, bundle: nil)
            modalPresentationStyle = .overFullScreen
            modalTransitionStyle = .crossDissolve
            overrideUserInterfaceStyle = app.traitCollection.userInterfaceStyle
        }
        required init?(coder: NSCoder) { fatalError() }

        override func viewDidLoad() {
            super.viewDidLoad()
            view.backgroundColor = UIColor(white: 0, alpha: 0.4)
            view.accessibilityViewIsModal = true
            let out = UITapGestureRecognizer(target: self, action: #selector(leave))
            out.delegate = self
            view.addGestureRecognizer(out)
            sheet.backgroundColor = Look.ground
            sheet.layer.cornerRadius = 24
            sheet.clipsToBounds = true
            heading.textColor = Look.ink
            heading.accessibilityTraits = .header
            note.font = Self.beside(.subheadline)
            note.textColor = Look.quiet
            for label in [heading, note] { label.numberOfLines = 0 }
            box.placeholder = Core.word("Master password")
            box.accessibilityLabel = box.placeholder
            box.isSecureTextEntry = true
            box.autocapitalizationType = .none
            box.autocorrectionType = .no
            box.returnKeyType = .go
            box.enablesReturnKeyAutomatically = true
            box.font = Look.font(.body)
            box.textColor = Look.ink
            box.backgroundColor = Look.wash
            box.layer.cornerRadius = 12
            box.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 12, height: 1))
            box.rightView = UIView(frame: CGRect(x: 0, y: 0, width: 12, height: 1))
            (box.leftViewMode, box.rightViewMode) = (.always, .always)
            box.delegate = self
            all.axis = .vertical
            all.spacing = 16
            accounts.axis = .vertical
            accounts.spacing = 8
            // At the largest text sizes two answers don't fit beside each other.
            let tall = Look.size.isAccessibilityCategory
            ends.axis = tall ? .vertical : .horizontal
            ends.spacing = 8
            let end = UIStackView(arrangedSubviews: tall ? [ends] : [UIView(), ends])
            [heading, box, note, accounts, end].forEach(all.addArrangedSubview)
            for (part, home) in [(sheet, view!), (room, sheet), (all, room)] as [(UIView, UIView)] { part.translatesAutoresizingMaskIntoConstraints = false; home.addSubview(part) }
            let safe = view.safeAreaLayoutGuide, keys = view.keyboardLayoutGuide
            let middle = sheet.centerYAnchor.constraint(equalTo: safe.centerYAnchor), wide = sheet.widthAnchor.constraint(equalToConstant: 400)
            let whole = room.heightAnchor.constraint(equalTo: all.heightAnchor, constant: 48)
            middle.priority = .defaultLow
            wide.priority = .defaultHigh
            whole.priority = .defaultLow + 1   // under what the words need: it scrolls, and squeezes none of them
            NSLayoutConstraint.activate([
                middle, wide, whole,
                sheet.centerXAnchor.constraint(equalTo: safe.centerXAnchor),
                sheet.leadingAnchor.constraint(greaterThanOrEqualTo: safe.leadingAnchor, constant: 24),
                sheet.topAnchor.constraint(greaterThanOrEqualTo: safe.topAnchor, constant: 16),
                sheet.bottomAnchor.constraint(lessThanOrEqualTo: keys.topAnchor, constant: -16),
                room.topAnchor.constraint(equalTo: sheet.topAnchor),
                room.bottomAnchor.constraint(equalTo: sheet.bottomAnchor),
                room.leadingAnchor.constraint(equalTo: sheet.leadingAnchor),
                room.trailingAnchor.constraint(equalTo: sheet.trailingAnchor),
                all.topAnchor.constraint(equalTo: room.contentLayoutGuide.topAnchor, constant: 24),
                all.bottomAnchor.constraint(equalTo: room.contentLayoutGuide.bottomAnchor, constant: -24),
                all.leadingAnchor.constraint(equalTo: room.frameLayoutGuide.leadingAnchor, constant: 24),
                all.trailingAnchor.constraint(equalTo: room.frameLayoutGuide.trailingAnchor, constant: -24),
                box.heightAnchor.constraint(greaterThanOrEqualToConstant: 48),
            ])
            show(first)
            NotificationCenter.default.addObserver(self, selector: #selector(seen), name: UIResponder.keyboardDidShowNotification, object: nil)
        }

        /// Beside the box, not as large as all else can be: with the keyboard up all of it is to be read at once.
        private static func beside(_ style: UIFont.TextStyle) -> UIFont {
            .preferredFont(forTextStyle: style, compatibleWith: UITraitCollection(preferredContentSizeCategory: min(Look.size, .accessibilityMedium)))
        }

        /// The box, and what is said under it, are what the person needs before them once the keyboard is up.
        @objc private func seen() {
            guard !box.isHidden else { return }
            view.layoutIfNeeded()
            room.scrollRectToVisible(all.convert(note.isHidden ? box.frame : box.frame.union(note.frame), to: room).insetBy(dx: 0, dy: -12), animated: false)
        }

        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            if !box.isHidden { box.becomeFirstResponder() }
        }

        func say(_ text: String) {
            note.text = text
            note.isHidden = text.isEmpty
            DispatchQueue.main.async { [weak self] in self?.seen() }
            if !text.isEmpty { UIAccessibility.post(notification: .announcement, argument: text) }
        }

        func show(_ said: [String: Any]) {
            heading.text = Core.fill(said["text"] as? String ?? "", said["with"] as? [String: String] ?? [:])
            say("")
            heading.font = said["password"] as? Bool == true
                ? Self.beside(.headline)
                : Look.font(.headline)
            let choices = said["choices"] as? [[String: Any]] ?? []
            box.isHidden = said["password"] as? Bool != true
            for old in accounts.arrangedSubviews + ends.arrangedSubviews { old.removeFromSuperview() }
            ends.addArrangedSubview(answer(Core.word(choices.isEmpty ? "Close" : "Not now"), .plain()) { [weak self] in self?.leave() })
            for one in choices {
                let id = one["id"] as? String ?? "", label = one["label"] as? String ?? ""
                // One is an answer, in the language in use; of several, each is an account's name as it is.
                if choices.count == 1 { ends.insertArrangedSubview(answer(Core.word(label), .filled()) { [weak self] in self?.press(id) }, at: ends.axis == .vertical ? 0 : 1) }
                else { accounts.addArrangedSubview(answer(label, .gray()) { [weak self] in self?.press(id) }) }
            }
            accounts.isHidden = choices.count < 2
            if !box.isHidden { if view.window != nil { box.becomeFirstResponder() } } else { box.resignFirstResponder() }
            UIAccessibility.post(notification: .screenChanged, argument: heading)
        }

        private func answer(_ word: String, _ kind: UIButton.Configuration, _ act: @escaping () -> Void) -> UIButton {
            var look = kind
            look.title = word
            look.cornerStyle = .capsule
            look.contentInsets = .init(top: 10, leading: 16, bottom: 10, trailing: 16)
            look.baseForegroundColor = kind == .filled() ? Look.ground : Look.ink
            if kind == .filled() { look.baseBackgroundColor = Look.ink } else if kind == .gray() { look.baseBackgroundColor = Look.wash }
            look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { was in var now = was; now.font = Look.font(.body); return now }
            let one = UIButton(configuration: look, primaryAction: UIAction { _ in act() })
            one.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch).isActive = true
            one.widthAnchor.constraint(greaterThanOrEqualToConstant: Look.touch).isActive = true
            one.accessibilityLabel = word
            return one
        }

        private func go() {
            let typed = box.text ?? ""
            guard !typed.isEmpty else { return }
            box.text = ""
            onPassword(typed)
        }

        private func press(_ id: String) { box.isHidden ? onChoice(id) : go() }

        func textFieldShouldReturn(_ field: UITextField) -> Bool { go(); return false }
        func gestureRecognizer(_ one: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool { touch.view.map { !$0.isDescendant(of: sheet) } ?? true }
        override func accessibilityPerformEscape() -> Bool { leave(); return true }

        @objc private func leave() { onLeave() }

        /// Put away, also when it is still on its way in.
        func away() {
            view.endEditing(true)
            guard let home = presentingViewController else { return }
            home.dismiss(animated: true)
        }
    }
}

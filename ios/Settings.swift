import AuthenticationServices
import PhotosUI
import UIKit

/// The language of the app's words. iOS keeps it, so its own Settings and ours are never of two minds.
enum Speech {
    static var now: String { Core.ask("languages")["now"] as? String ?? "en" }
    static var right: Bool { ["ar", "ur"].contains(now) }

    /// The phone's own, whatever this app was given.
    static var phone: String {
        let all = CFPreferencesCopyValue("AppleLanguages" as CFString, kCFPreferencesAnyApplication, kCFPreferencesCurrentUser, kCFPreferencesAnyHost) as? [String]
        return all?.first ?? Locale.preferredLanguages.first ?? "en"
    }

    /// Chosen for this app alone; none: the phone's.
    static var chosen: String? {
        (UserDefaults.standard.persistentDomain(forName: Bundle.main.bundleIdentifier ?? "")?["AppleLanguages"] as? [String])?.first
    }

    static func choose(_ code: String?) {
        if let code { UserDefaults.standard.set([code == "zh-CN" ? "zh-Hans" : code], forKey: "AppleLanguages") } else { UserDefaults.standard.removeObject(forKey: "AppleLanguages") }
        Core.open(code ?? phone)
    }
}

/// The colours behind a new tab: the desktop's (src/view.rs, GRADIENTS), and the ones light words are read on.
enum Wall {
    static let all: [(id: String, name: () -> String, top: UInt32, end: UInt32, dark: Bool)] = [
        ("wheat", { Core.word("Wheat") }, 0xfff8ee, 0xfedab8, false), ("melon", { Core.word("Melon") }, 0xfef2dc, 0xffc98f, false),
        ("lagoon", { Core.word("Lagoon") }, 0xd5e3e3, 0x7799a5, false), ("tide", { Core.word("Tide") }, 0x82c0cc, 0x16697a, true),
        ("seaweed", { Core.word("Seaweed") }, 0x254a50, 0x0e1f22, true), ("noir", { Core.word("Noir") }, 0x1e1e1e, 0x0b0b0b, true),
    ]
    /// The desktop's one-press colours (src/view.rs, SWATCHES).
    static let swatches: [(value: String, name: () -> String)] = [
        ("#D5E3E3", { Core.word("Silver lake") }), ("#7799A5", { Core.word("Lagoon") }), ("#254A50", { Core.word("Seaweed") }),
        ("#FEF2DC", { Core.word("Wheat") }), ("#FEDAB8", { Core.word("Melon") }), ("#FFF8EE", { Core.word("Cream") }),
        ("#EDE7E3", { Core.word("Stone") }), ("#FFA62B", { Core.word("Amber") }), ("#131313", { Core.word("Noir") }),
    ]
    static let file = "wall.jpg"

    static func hex(_ text: String) -> UInt32? {
        let digits = text.trimmingCharacters(in: .whitespaces).trimmingCharacters(in: CharacterSet(charactersIn: "#"))
        return digits.count == 6 ? UInt32(digits, radix: 16) : nil
    }

    static func light(_ c: UInt32) -> Double { (0.2126 * Double(c >> 16) + 0.7152 * Double(c >> 8 & 255) + 0.0722 * Double(c & 255)) / 255 }

    static func colour(_ c: UInt32, dim: CGFloat = 1) -> UIColor {
        UIColor(red: CGFloat(c >> 16) / 255 * dim, green: CGFloat(c >> 8 & 255) / 255 * dim, blue: CGFloat(c & 255) / 255 * dim, alpha: 1)
    }
}

/// One screen of Settings. What it shows is made anew after each change, so it is never behind what is kept.
final class Sheet: Page {
    private let make: (Sheet) -> [UIView]
    private let room = UIScrollView(), all = UIStackView()

    init(_ name: @escaping () -> String, behind: @escaping () -> String, _ make: @escaping (Sheet) -> [UIView]) {
        self.make = make
        super.init(name, behind: behind)
    }
    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        all.axis = .vertical
        all.spacing = 24
        room.keyboardDismissMode = .onDrag
        for (part, home) in [(room, view!), (all, room)] as [(UIView, UIView)] { part.translatesAutoresizingMaskIntoConstraints = false; home.addSubview(part) }
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            room.topAnchor.constraint(equalTo: back.bottomAnchor),
            room.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            room.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            room.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            all.topAnchor.constraint(equalTo: room.contentLayoutGuide.topAnchor, constant: 8),
            all.bottomAnchor.constraint(equalTo: room.contentLayoutGuide.bottomAnchor, constant: -24),
            all.leadingAnchor.constraint(equalTo: room.frameLayoutGuide.leadingAnchor, constant: 16),
            all.trailingAnchor.constraint(equalTo: room.frameLayoutGuide.trailingAnchor, constant: -16),
        ])
        fill()
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        refresh()
    }

    func refresh() {
        guard isViewLoaded else { return }
        let at = UIAccessibility.isVoiceOverRunning ? (UIAccessibility.focusedElement(using: .notificationVoiceOver) as? NSObject)?.accessibilityLabel : nil
        words()
        fill()
        if let at, let same = rows.first(where: { $0.accessibilityLabel == at }) { UIAccessibility.post(notification: .layoutChanged, argument: same) }
    }

    private func fill() {
        all.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for part in [heading] + make(self) { all.addArrangedSubview(part) }
        all.setCustomSpacing(16, after: heading)
    }

    /// Every press there is, for VoiceOver's place and the tests.
    var rows: [UIControl] {
        func under(_ view: UIView) -> [UIControl] { view.subviews.flatMap { ($0 as? UIControl).map { [$0] } ?? under($0) } }
        return under(all)
    }

    // MARK: What it is made of

    /// Rows on a card, a fine line between them.
    static func card(_ rows: [UIView]) -> UIView {
        let card = Card(line: Look.line), stack = UIStackView()
        card.backgroundColor = Look.card
        card.layer.cornerRadius = Look.corner
        card.clipsToBounds = true
        stack.axis = .vertical
        for (i, row) in rows.enumerated() {
            if i > 0 { stack.addArrangedSubview(hairline()) }
            stack.addArrangedSubview(row)
        }
        stack.translatesAutoresizingMaskIntoConstraints = false
        card.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: card.topAnchor), stack.bottomAnchor.constraint(equalTo: card.bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: card.leadingAnchor), stack.trailingAnchor.constraint(equalTo: card.trailingAnchor),
        ])
        return card
    }

    /// A name, a word about it, and what there is to choose from.
    static func block(_ title: String, _ said: String? = nil, _ body: UIView? = nil) -> UIView {
        let name = UILabel(), note = UILabel(), stack = UIStackView(arrangedSubviews: [name])
        name.text = title
        name.font = Look.font(.body)
        name.textColor = Look.ink
        note.text = said
        note.font = Look.font(.subheadline)
        note.textColor = Look.quiet
        for label in [name, note] { label.adjustsFontForContentSizeCategory = true; label.numberOfLines = 0 }
        if said != nil { stack.addArrangedSubview(note) }
        if let body { stack.setCustomSpacing(16, after: stack.arrangedSubviews.last!); stack.addArrangedSubview(body) }
        stack.axis = .vertical
        stack.spacing = 2
        stack.isLayoutMarginsRelativeArrangement = true
        stack.insetsLayoutMarginsFromSafeArea = false
        stack.directionalLayoutMargins = .init(top: 16, leading: 16, bottom: 16, trailing: 16)
        return stack
    }

    /// A few choices side by side, going on to a new line when the next does not fit.
    static func choices(_ all: [(String, String)], _ now: String, _ then: @escaping (String) -> Void) -> UIView {
        Flow(all.map { id, word in
            let on = id == now, button = UIButton(type: .custom)
            var look = UIButton.Configuration.filled()
            look.title = word
            look.baseBackgroundColor = on ? Look.ink : Look.grey(0xe7, 0x3a)
            look.baseForegroundColor = on ? Look.ground : Look.ink
            look.background.cornerRadius = 8
            look.cornerStyle = .fixed
            look.contentInsets = .init(top: 10, leading: 16, bottom: 10, trailing: 16)
            look.titleLineBreakMode = .byWordWrapping
            look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { was in var now = was; now.font = Look.font(.subheadline); return now }
            button.configuration = look
            button.accessibilityTraits = on ? [.button, .selected] : .button
            button.addAction(UIAction { _ in then(id) }, for: .touchUpInside)
            return button
        })
    }
}

/// Its parts in lines, as words are: each as wide as it needs, the next line when the room runs out.
final class Flow: UIView {
    private let parts: [UIView]
    private let gap: CGFloat = 8
    private var high: CGFloat = 0

    init(_ parts: [UIView]) {
        self.parts = parts
        super.init(frame: .zero)
        parts.forEach(addSubview)
    }
    required init?(coder: NSCoder) { fatalError() }

    /// On one line when they fit, each as wide as its words. Otherwise in equal columns, as many as the widest
    /// allows, so that the lines stand under each other instead of ending raggedly.
    private func place(_ width: CGFloat, _ put: Bool) -> CGFloat {
        guard width > 0, !parts.isEmpty else { return 0 }
        let right = effectiveUserInterfaceLayoutDirection == .rightToLeft
        let wide = parts.map { min(width, max(64, ceil($0.systemLayoutSizeFitting(CGSize(width: width, height: 0), withHorizontalFittingPriority: .fittingSizeLevel, verticalFittingPriority: .fittingSizeLevel).width))) }
        let one = wide.reduce(0, +) + gap * CGFloat(parts.count - 1) <= width
        // As few lines as the widest allows, with the choices shared evenly among them: four make two and two, not three and one.
        let most = one ? parts.count : max(1, min(parts.count, Int((width + gap) / (wide.max()! + gap))))
        let lines = (parts.count + most - 1) / most, columns = (parts.count + lines - 1) / lines
        let column = (width - gap * CGFloat(columns - 1)) / CGFloat(columns)
        var y: CGFloat = 0, x: CGFloat = 0
        for start in stride(from: 0, to: parts.count, by: columns) {
            let line = Array(start..<min(parts.count, start + columns))
            let sizes = line.map { i -> CGSize in
                let w = one ? wide[i] : floor(column)
                return CGSize(width: w, height: max(Look.touch, ceil(parts[i].systemLayoutSizeFitting(CGSize(width: w, height: 0), withHorizontalFittingPriority: .required, verticalFittingPriority: .fittingSizeLevel).height)))
            }
            let tall = sizes.map(\.height).max() ?? Look.touch
            x = 0
            for (i, size) in zip(line, sizes) {
                if put { parts[i].frame = CGRect(x: right ? width - x - size.width : x, y: y, width: size.width, height: tall) }
                x += (one ? size.width : column) + gap
            }
            y += tall + gap
        }
        return y - gap
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let now = place(bounds.width, true)
        if abs(now - high) > 0.5 { high = now; invalidateIntrinsicContentSize() }
    }

    override var intrinsicContentSize: CGSize { CGSize(width: UIView.noIntrinsicMetric, height: high > 0 ? high : Look.touch) }

    override func traitCollectionDidChange(_ before: UITraitCollection?) {
        super.traitCollectionDidChange(before)
        setNeedsLayout()
    }
}

/// A background to choose, seen small.
private final class Swatch: UIControl {
    private let box = UIView(), name = UILabel(), fade = CAGradientLayer(), on: Bool

    init(_ word: String, _ colours: [UIColor], _ picture: UIImage?, on: Bool, _ act: @escaping () -> Void) {
        self.on = on
        super.init(frame: .zero)
        box.layer.cornerRadius = 8
        box.clipsToBounds = true
        box.isUserInteractionEnabled = false
        box.backgroundColor = Look.wash
        fade.colors = colours.map(\.cgColor)
        fade.startPoint = CGPoint(x: 0.33, y: 0.03)
        fade.endPoint = CGPoint(x: 0.67, y: 0.97)
        box.layer.addSublayer(fade)
        let image = UIImageView(image: picture ?? (colours.isEmpty ? Look.plus : nil))
        image.contentMode = picture == nil ? .center : .scaleAspectFill
        image.tintColor = Look.ink
        image.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        box.addSubview(image)
        name.text = word
        name.font = Look.font(.footnote)
        name.adjustsFontForContentSizeCategory = true
        name.textColor = Look.ink
        name.textAlignment = .center
        // Words are kept whole: a name too wide for its line is drawn a little smaller instead of being broken.
        name.numberOfLines = word.contains(" ") ? 2 : 1
        name.lineBreakStrategy = []
        name.adjustsFontSizeToFitWidth = true
        name.minimumScaleFactor = 0.6
        for part in [box, name] { part.translatesAutoresizingMaskIntoConstraints = false; addSubview(part) }
        NSLayoutConstraint.activate([
            box.topAnchor.constraint(equalTo: topAnchor, constant: 4), box.heightAnchor.constraint(equalToConstant: 56),
            box.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4), box.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            name.topAnchor.constraint(equalTo: box.bottomAnchor, constant: 8), name.bottomAnchor.constraint(lessThanOrEqualTo: bottomAnchor),
            name.leadingAnchor.constraint(equalTo: leadingAnchor), name.trailingAnchor.constraint(equalTo: trailingAnchor),
        ])
        layer.cornerRadius = 12
        isAccessibilityElement = true
        accessibilityLabel = word
        accessibilityTraits = on ? [.button, .selected] : .button
        addAction(UIAction { _ in act() }, for: .touchUpInside)
    }
    required init?(coder: NSCoder) { fatalError() }
    private let ring = CAShapeLayer()

    override func layoutSubviews() {
        super.layoutSubviews()
        fade.frame = box.bounds
        // Around it, with a gap: a ring is seen on every colour.
        if ring.superlayer == nil { ring.fillColor = nil; layer.addSublayer(ring) }
        ring.path = UIBezierPath(roundedRect: on ? box.frame.insetBy(dx: -3, dy: -3) : box.frame, cornerRadius: on ? 11 : 8).cgPath
        ring.lineWidth = on ? 2 : 1 / traitCollection.displayScale
        ring.strokeColor = (on ? Look.ink : Look.grey(0xd4, 0x52)).resolvedColor(with: traitCollection).cgColor
    }
    override func traitCollectionDidChange(_ before: UITraitCollection?) { super.traitCollectionDidChange(before); setNeedsLayout() }
}

/// The screens of Settings, with the desktop's words where it has them.
@MainActor
final class Settings: NSObject, PHPickerViewControllerDelegate {
    private let app: Screen
    private weak var book: UINavigationController?
    private weak var appearance: Sheet?

    init(_ app: Screen) { self.app = app }
    /// The one on the screen, for the test.
    private(set) static weak var shown: Settings?

    func open(over screen: UIViewController) {
        let book = Book(rootViewController: home())
        book.overrideUserInterfaceStyle = .unspecified
        self.book = book
        Self.shown = self
        screen.present(book, animated: true)
    }

    /// Made again, at Language, so that every screen is laid out the way the new language is read.
    func reopen() {
        guard let book, let screen = book.presentingViewController else { return }
        book.dismiss(animated: false) {
            let again = Book(rootViewController: self.home())
            again.pushViewController(self.language(), animated: false)
            self.book = again
            screen.present(again, animated: false)
        }
    }

    private func go(_ to: Page) -> () -> Void { { [weak self] in self?.book?.pushViewController(to, animated: true) } }

    private func home() -> Sheet {
        Sheet({ Core.word("Settings") }, behind: { Core.word("Back") }) { [self] _ in
            [Sheet.card([
                Row(Look.brush, Core.word("Appearance"), .chevron) { self.go(self.looks())() },
                Row(Look.globe, Core.word("Language"), .chevron) { self.go(self.language())() },
                Row(Look.find, Core.word("Search"), .chevron) { self.go(self.search())() },
                Row(Look.shield, Core.word("Privacy"), .chevron) { self.go(self.privacy())() },
                Row(Look.lock, Core.word("Passwords"), .chevron) { self.go(self.passwords())() },
                Row(Look.about, Core.word("About"), .chevron) { self.go(self.about())() },
            ])]
        }
    }

    private let behind = { Core.word("Settings") }

    private func set(_ name: String, _ value: Any, _ sheet: Sheet?) {
        app.set(name, value)
        sheet?.refresh()
    }

    // MARK: Appearance

    private func looks() -> Sheet {
        let sheet = Sheet({ Core.word("Appearance") }, behind: behind) { [self] sheet in
            let now = app.prefs, kind = now["wall"] as? String ?? "gradient", value = now["wall_value"] as? String ?? ""
            let strength = now["wall_strength"] as? Double ?? 1
            // Choosing a kind shows its first choice at once; a picture is asked for when there is none yet.
            let choose = { [weak sheet] (to: String) in
                guard to != kind else { return }
                switch to {
                case "colour": self.app.set("wall_value", Wall.swatches[3].value)
                case "gradient": self.app.set("wall_value", Wall.all[0].id)
                case "picture":
                    guard FileManager.default.fileExists(atPath: Core.dir.appendingPathComponent(Wall.file).path) else { return self.pick() }
                    self.app.set("wall_value", Wall.file)
                default: break
                }
                self.set("wall", to, sheet)
            }
            var swatches: [UIView] = []
            switch kind {
            case "gradient":
                swatches = Wall.all.map { one in
                    Swatch(one.name(), [Wall.colour(one.top), Wall.colour(one.end)], nil, on: value == one.id) { [weak sheet] in self.set("wall_value", one.id, sheet) }
                }
            case "colour":
                swatches = Wall.swatches.map { one in
                    let c = Wall.colour(Wall.hex(one.value) ?? 0)
                    return Swatch(one.name(), [c, c], nil, on: value.uppercased() == one.value) { [weak sheet] in self.set("wall_value", one.value, sheet) }
                }
            case "picture":
                swatches = [Swatch(Core.word("A picture"), [], app.newTab.picture, on: true) { self.pick() }]
            default: break
            }
            var background: [UIView] = [Sheet.block(Core.word("Behind a blank tab"), Core.word("Pastel, noir, or a picture of your own"),
                Sheet.choices([("none", Core.word("Off")), ("colour", Core.word("A colour")), ("gradient", Core.word("A gradient")), ("picture", Core.word("A picture"))], kind, choose))]
            if !swatches.isEmpty { background[0] = Sheet.block(Core.word("Behind a blank tab"), Core.word("Pastel, noir, or a picture of your own"), Self.stack([
                Sheet.choices([("none", Core.word("Off")), ("colour", Core.word("A colour")), ("gradient", Core.word("A gradient")), ("picture", Core.word("A picture"))], kind, choose),
                Self.grid(swatches)])) }
            if kind != "none" {
                let at = strength >= 0.85 ? "1" : strength >= 0.55 ? "0.7" : "0.4"
                background.append(Sheet.block(Core.word("Strength"), Core.word("How strongly the background shows"),
                    Sheet.choices([("1", Self.percent(1)), ("0.7", Self.percent(0.7)), ("0.4", Self.percent(0.4))], at) { [weak sheet] in self.set("wall_strength", Double($0) ?? 1, sheet) }))
                background.append(toggle(Core.word("Behind the tab grid too"), Core.word("Your tabs and their groups lie on it"), "wall_behind", sheet))
            }
            return [
                // For older eyes, for dyslexia, and for fewer distractions: first, where it is found.
                Sheet.card([
                    Sheet.block(Core.word("Text size"), Core.word("The app's words and the pages, larger for easier reading"),
                                Sheet.choices([("phone", Core.word("Like my phone")), ("large", Core.word("Large")), ("larger", Core.word("Larger")), ("largest", Core.word("Largest"))],
                                              now["text_size"] as? String ?? "phone") { [weak sheet] in self.set("text_size", $0, sheet) }),
                    toggle(Core.word("Easier to read pages"), Core.word("A plain font, with more room between letters, words and lines. It can help with dyslexia"), "easy_read", sheet),
                    toggle(Core.word("Fewer distractions"), Core.word("Nothing on a page moves or plays until you tap it, and the app keeps still"), "calm", sheet),
                ]),
                Sheet.card([
                    Sheet.block(Core.word("Light or dark"), Core.word("System follows your phone"),
                                Sheet.choices([("system", Core.word("System")), ("light", Core.word("Light")), ("dark", Core.word("Dark"))], now["theme"] as? String ?? "system") { [weak sheet] in self.set("theme", $0, sheet) }),
                    toggle(Core.word("Darken pages that stay light"), Core.word("In dark mode, pages with no dark look of their own are darkened"), "dusk", sheet),
                ]),
                Sheet.card([
                    Sheet.block(Core.word("Address bar"), Core.word("Where the bar sits"),
                                Sheet.choices([("bottom", Core.word("Bottom")), ("top", Core.word("Top"))], now["bar"] as? String ?? "bottom") { [weak sheet] in self.set("bar", $0, sheet) }),
                    Sheet.block(Core.word("The page"), Core.word("As a card leaves a little room around the page, with rounded corners"),
                                Sheet.choices([("card", Core.word("As a card")), ("edge", Core.word("Edge to edge"))], now["page_card"] as? Bool == false ? "edge" : "card") { [weak sheet] in self.set("page_card", $0 == "card", sheet) }),
                ]),
                Sheet.card(background),
                Sheet.card([
                    Sheet.block(Core.word("Private tabs"), Core.word("How private tabs and their groups look"),
                                Sheet.choices([("dark", Core.word("Always dark")), ("own", Core.word("Like other tabs"))], now["private_look"] as? String ?? "dark") { [weak sheet] in self.set("private_look", $0, sheet) }),
                ]),
            ]
        }
        appearance = sheet
        return sheet
    }

    private static func percent(_ v: Double) -> String { v.formatted(.percent.precision(.fractionLength(0)).locale(Locale(identifier: Speech.now))) }

    private static func stack(_ parts: [UIView]) -> UIView {
        let all = UIStackView(arrangedSubviews: parts)
        all.axis = .vertical
        all.spacing = 16
        return all
    }

    /// Three to a line (two with the largest words), all the same width; the last line keeps the grid's columns.
    private static func grid(_ swatches: [UIView]) -> UIView {
        let grid = UIStackView()
        grid.axis = .vertical
        grid.spacing = 8
        // Two to a line when the words are at their largest, so that no name is broken.
        let across = Look.size.isAccessibilityCategory ? 2 : 3
        for from in stride(from: 0, to: swatches.count, by: across) {
            let line = UIStackView(arrangedSubviews: (from..<from + across).map { $0 < swatches.count ? swatches[$0] : UIView() })
            line.distribution = .fillEqually
            line.spacing = 8
            line.alignment = .top
            grid.addArrangedSubview(line)
        }
        return grid
    }

    private func toggle(_ title: String, _ said: String?, _ name: String, _ sheet: Sheet) -> Row {
        let on = app.prefs[name] as? Bool ?? false
        return Row(nil, title, note: said, .on(on), setting: true) { [weak sheet] in self.set(name, !on, sheet) }
    }

    /// The system's own picker: the app is given the picture chosen, and nothing else.
    private func pick() {
        var what = PHPickerConfiguration()
        what.filter = .images
        let picker = PHPickerViewController(configuration: what)
        picker.delegate = self
        book?.present(picker, animated: true)
    }

    func picker(_ picker: PHPickerViewController, didFinishPicking found: [PHPickerResult]) {
        picker.dismiss(animated: true)
        guard let from = found.first?.itemProvider, from.canLoadObject(ofClass: UIImage.self) else { return }
        from.loadObject(ofClass: UIImage.self) { image, _ in
            guard let image = image as? UIImage else { return }
            // As large as the screen needs, and no more.
            let most: CGFloat = 2800, k = min(1, most / max(image.size.width * image.scale, image.size.height * image.scale))
            let size = CGSize(width: image.size.width * image.scale * k, height: image.size.height * image.scale * k)
            let how = UIGraphicsImageRendererFormat()
            how.scale = 1
            how.opaque = true
            let data = UIGraphicsImageRenderer(size: size, format: how).jpegData(withCompressionQuality: 0.85) { _ in image.draw(in: CGRect(origin: .zero, size: size)) }
            DispatchQueue.main.async { MainActor.assumeIsolated { self.hang(data) } }
        }
    }

    func hang(_ picture: Data) {
        guard (try? picture.write(to: Core.dir.appendingPathComponent(Wall.file), options: .atomic)) != nil else { return }
        app.set("wall_value", Wall.file)
        set("wall", "picture", appearance)
    }

    // MARK: Language

    private func language() -> Sheet {
        Sheet({ Core.word("Language") }, behind: behind) { [self] sheet in
            let said = Core.ask("languages"), all = said["languages"] as? [[String: String]] ?? []
            let base = { (code: String) in code.split(separator: "-").first.map(String.init) ?? code }
            let own = all.first { base($0["code"] ?? "") == base(Speech.phone) }?["name"] ?? "English"
            let chosen = Speech.chosen
            let choose = { [weak sheet] (code: String?) in
                Speech.choose(code)
                self.app.speak()
                self.reopen()
            }
            let first = Row(nil, Core.fill("This phone's ({name})", ["name": own]), .check(chosen == nil)) { choose(nil) }
            return [Sheet.card([first]), Sheet.card(all.map { one in
                let code = one["code"] ?? "en"
                return Row(nil, one["name"] ?? code, .check(chosen.map { base($0) == base(code) } ?? false)) { choose(code) }
            })]
        }
    }

    // MARK: Search

    private func search() -> Sheet {
        Sheet({ Core.word("Search") }, behind: behind) { [self] sheet in
            let now = app.prefs, engine = now["engine"] as? String ?? "google", custom = now["custom_engine"] as? String ?? ""
            var rows: [UIView] = (now["engines"] as? [[String: String]] ?? []).map { one in
                Row(nil, one["name"] ?? "", .check(one["id"] == engine)) { [weak sheet] in self.set("engine", one["id"] ?? "google", sheet) }
            }
            rows.append(Row(nil, Core.word("Custom"), note: engine == "custom" ? custom : nil, .check(engine == "custom"), setting: true) { [weak sheet] in self.ownEngine(custom, sheet) })
            let words: [UIView] = (now["keywords"] as? [[String: String]] ?? []).map { one in
                let word = one["keyword"] ?? ""
                return Row(nil, word, note: one["site"], .mark(Look.close), setting: true) { [weak sheet] in
                    sheet?.ask("\(word) · \(one["site"] ?? "")", yes: Core.word("Remove"), destructive: true) { _ in
                        _ = Core.ask("remove keyword", ["keyword": word])
                        self.app.settled(nil)
                        sheet?.refresh()
                    }
                }
            }
            return [
                Sheet.card([Sheet.block(Core.word("Search engine"), Core.word("Where words typed in the field are searched"))] + rows),
                Sheet.card([Sheet.block(Core.word("Site keywords"), Core.word("Type a keyword and words, like “yt cats”, to search that site directly"))] + words
                           + [Row(Look.plus, Core.word("Add")) { [weak sheet] in self.keyword(nil, ["", ""], sheet) }]),
            ]
        }
    }

    private static func plain(_ hint: String, _ text: String) -> (UITextField) -> Void {
        { $0.placeholder = hint; $0.text = text; $0.autocapitalizationType = .none; $0.autocorrectionType = .no; $0.keyboardType = .URL }
    }

    private func ownEngine(_ now: String, _ sheet: Sheet?, _ why: String? = nil) {
        sheet?.ask(Core.word("Custom"), why, fields: [Self.plain("https://example.com/search?q=%s", now)], yes: Core.word("Save")) { said in
            if let no = self.app.set("custom_engine", said[0]) { self.ownEngine(said[0], sheet, no) }
            sheet?.refresh()
        }
    }

    private func keyword(_ why: String?, _ now: [String], _ sheet: Sheet?) {
        sheet?.ask(Core.word("Site keywords"), why, fields: [Self.plain("yt", now[0]), Self.plain("https://www.youtube.com/results?search_query=%s", now[1])], yes: Core.word("Add")) { said in
            if let no = Core.ask("add keyword", ["keyword": said[0], "template": said[1]])["no"] as? String { return self.keyword(no, said, sheet) }
            self.app.settled(nil)
            sheet?.refresh()
        }
    }

    // MARK: Privacy

    private func privacy() -> Sheet {
        Sheet({ Core.word("Privacy") }, behind: behind) { [self] sheet in
            [
                Sheet.card([toggle(Core.word("Block ads and trackers"), nil, "shield", sheet)]),
                Sheet.card([
                    Row(Look.history, Core.word("Clear history")) { [weak sheet] in
                        sheet?.ask(Core.word("Clear history"), yes: Core.word("Delete"), destructive: true) { _ in self.app.forget(["from": 0]) { self.say(Core.word("History cleared"), sheet) } }
                    },
                    Row(Look.globe, Core.word("Cookies and site data"), note: Core.word("Clearing signs you out of sites"), setting: true) { [weak sheet] in
                        sheet?.ask(Core.word("Cookies and site data"), Core.word("Clearing signs you out of sites"), yes: Core.word("Clear data"), destructive: true) { _ in
                            self.app.clearData { self.say(Core.word("Cookies and site data cleared"), sheet) }
                        }
                    },
                ]),
            ]
        }
    }

    private func say(_ text: String, _ sheet: Sheet?) { if let view = sheet?.view { Note.show(text, in: view, above: view.safeAreaLayoutGuide.bottomAnchor) } }

    // MARK: Passwords and About

    private func passwords() -> Sheet {
        Sheet({ Core.word("Passwords") }, behind: behind) { _ in
            [Sheet.card([
                Sheet.block(Core.word("Who keeps your passwords"), Core.fill("Your phone fills them in from the password manager chosen in its settings. {app} keeps none.", [:])),
                Row(Look.settings, Core.word("Open the phone's settings")) { ASSettingsHelper.openCredentialProviderAppSettings { _ in } },
            ])]
        }
    }

    private func about() -> Sheet {
        Sheet({ Core.word("About") }, behind: behind) { _ in
            let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""
            return [Sheet.card([
                Sheet.block("Antarjāla " + version, Core.word("“The net between”: a quiet web browser. Your phone's own web engine draws the pages.")),
                Sheet.block(Core.word("Credits"), Core.word("Reader script and ad-block rules come from Search by Office Commun, MIT licence.")),
            ])]
        }
    }
}

/// A short word over the screen, that goes by itself.
@MainActor
enum Note {
    private static weak var last: UIView?

    static func show(_ text: String, in home: UIView, above edge: NSLayoutYAxisAnchor, below: Bool = false) {
        last?.removeFromSuperview()
        let note = UIView(), words = UILabel()
        words.text = text
        words.font = Look.font(.subheadline)
        words.adjustsFontForContentSizeCategory = true
        words.textColor = Look.ground
        words.textAlignment = .center
        words.numberOfLines = 0
        note.backgroundColor = Look.ink
        note.layer.cornerRadius = Look.corner
        note.isUserInteractionEnabled = false
        note.accessibilityIdentifier = text
        for (part, to) in [(note, home), (words, note)] { part.translatesAutoresizingMaskIntoConstraints = false; to.addSubview(part) }
        NSLayoutConstraint.activate([
            below ? note.topAnchor.constraint(equalTo: edge, constant: 8) : note.bottomAnchor.constraint(equalTo: edge, constant: -8),
            note.centerXAnchor.constraint(equalTo: home.centerXAnchor),
            note.leadingAnchor.constraint(greaterThanOrEqualTo: home.safeAreaLayoutGuide.leadingAnchor, constant: 16),
            words.topAnchor.constraint(equalTo: note.topAnchor, constant: 12), words.bottomAnchor.constraint(equalTo: note.bottomAnchor, constant: -12),
            words.leadingAnchor.constraint(equalTo: note.leadingAnchor, constant: 16), words.trailingAnchor.constraint(equalTo: note.trailingAnchor, constant: -16),
        ])
        last = note
        note.alpha = 0
        UIView.animate(withDuration: 0.2) { note.alpha = 1 }
        UIView.animate(withDuration: 0.3, delay: 2.8) { note.alpha = 0 } completion: { _ in note.removeFromSuperview() }
        UIAccessibility.post(notification: .announcement, argument: text)
    }

    static var said: String { last?.accessibilityIdentifier ?? "" }
}

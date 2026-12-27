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
        view.keyboardLayoutGuide.usesBottomSafeArea = false
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            room.topAnchor.constraint(equalTo: back.bottomAnchor),
            room.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            room.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            room.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor),   // what is written stays above the keys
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

    func openVault(over screen: UIViewController) {
        let book = Book(rootViewController: vaultList(behind: { Core.word("Back") }))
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
                Row(Look.cloud, Core.word("Sync"), .chevron) { self.go(self.syncSheet())() },
                Row(Look.spark, Core.word("AI Assistant"), .chevron) { self.go(self.aiSheet())() },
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
                    toggle(Core.word("Site tiles on a new tab"), Core.word("The sites in the Home folder of your bookmarks"), "tiles", sheet),
                    toggle(Core.word("Show how far you've read"), Core.word("The tab in front fills as you scroll down its page"), "shows_reading", sheet),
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

    /// As typed: no capitals, corrections or curled quotes. The keys for addresses have no space.
    private static func plain(_ hint: String, _ text: String, _ keys: UIKeyboardType = .URL) -> (UITextField) -> Void {
        {
            $0.placeholder = hint; $0.accessibilityLabel = hint; $0.text = text; $0.keyboardType = keys
            $0.autocapitalizationType = .none; $0.autocorrectionType = .no; $0.smartQuotesType = .no; $0.smartDashesType = .no
        }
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
        Sheet({ Core.word("Passwords") }, behind: behind) { [self] sheet in
            let now = app.prefs
            let keeper = now["passwords"] as? String ?? "browser"
            let saving = now["password_saving"] as? String ?? "save"
            let lockMins = "\(now["vault_lock_minutes"] as? Int ?? 15)"
            let clipSecs = "\(now["vault_clipboard_seconds"] as? Int ?? 30)"
            var cards: [UIView] = [
                Sheet.card([
                    Sheet.block(Core.word("Who keeps your passwords"), Core.word("Choose a password manager to have it save and fill sign-ins instead"),
                                Sheet.choices([("browser", Core.word("This browser")), ("bitwarden", "Bitwarden / Vaultwarden"), ("system", Core.word("This phone"))], keeper) { [weak sheet] in
                                    self.set("passwords", $0, sheet)
                                })
                ])
            ]
            if keeper == "browser" || keeper == "bitwarden" {
                cards.append(Sheet.card([
                    Sheet.block(Core.word("When you sign in"), Core.word("Save new and changed passwords on their own, with Undo, or ask each time"),
                                Sheet.choices([("save", Core.word("Save on its own")), ("ask", Core.word("Ask each time"))], saving) { [weak sheet] in self.set("password_saving", $0, sheet) }),
                    Sheet.block(Core.word("Auto-lock vault"), Core.word("Locks your passwords automatically after you step away"),
                                Sheet.choices([("5", "5 min"), ("15", "15 min"), ("30", "30 min"), ("60", Core.word("An hour")), ("0", Core.word("Never"))], lockMins) { [weak sheet] in self.set("vault_lock_minutes", Int($0) ?? 15, sheet) }),
                    Sheet.block(Core.word("Clipboard auto-clear"), Core.word("Clears a copied password from the clipboard after a short time"),
                                Sheet.choices([("15", "15 s"), ("30", "30 s"), ("60", "60 s")], clipSecs) { [weak sheet] in self.set("vault_clipboard_seconds", Int($0) ?? 30, sheet) }),
                    toggle(Core.word("HTTPS only"), Core.word("Fill passwords on secure https sites only"), "vault_require_https", sheet),
                ]))
            }
            switch keeper {
            case "browser":
                let unlocked = app.vault.ensureSelfOpen()
                let st = Core.ask("vault_status")
                let hasMaster = st["has_master"] as? Bool == true
                let hr = st["health"] as? [String: Any]
                let n = hr?["total"] as? Int ?? 0
                let w = hr?["weak"] as? Int ?? 0
                let r = hr?["reused"] as? Int ?? 0
                let desc = unlocked
                    ? ((w > 0 || r > 0)
                        ? Core.fill("{n} saved logins. {w} short, {r} reused.", ["n": "\(n)", "w": "\(w)", "r": "\(r)"])
                        : Core.fill("{n} saved logins, encrypted on this device", ["n": "\(n)"]))
                    : Core.word(hasMaster ? "Locked. Enter your master password to unlock" : "Vault locked")
                var rows: [UIView] = [
                    Sheet.block(Core.word("Saved passwords"), desc),
                    Row(Look.lock, Core.word("Show"), .chevron) { self.go(self.vaultList())() },
                    Row(Look.plus, Core.word("Generate")) {
                        if let pw = Core.ask("vault_generate", ["length": 20])["password"] as? String {
                            self.app.vault.copySecret(pw)
                        }
                    },
                ]
                // A vault that won't open has no master password to be given: a new one would start it empty.
                if unlocked || hasMaster {
                    rows.append(Row(Look.lock, Core.word("Master password"), note: Core.word("Lock your saved passwords with a master password")) { [weak sheet] in
                        let passField: (UITextField) -> Void = { $0.placeholder = Core.word("Master password"); $0.isSecureTextEntry = true; $0.autocapitalizationType = .none; $0.autocorrectionType = .no }
                        let newField: (UITextField) -> Void = { $0.placeholder = Core.word("New master password"); $0.isSecureTextEntry = true; $0.autocapitalizationType = .none; $0.autocorrectionType = .no }
                        let fields = hasMaster ? [passField, newField] : [newField]
                        sheet?.ask(Core.word("Master password"), nil, fields: fields, yes: Core.word("Save")) { said in
                            let cur = hasMaster ? said[0] : ""
                            let next = hasMaster ? said[1] : said[0]
                            self.app.vault.setMaster(cur, next) { wrong in
                                self.say(wrong ?? Core.word("Master password updated"), sheet)
                                sheet?.refresh()
                            }
                        }
                    })
                }
                rows.append(Row(Look.lock, Core.word("Lock")) { [weak sheet] in
                    _ = Core.ask("vault_lock")
                    self.say(Core.word("Vault locked"), sheet)
                    sheet?.refresh()
                })
                cards.append(Sheet.card(rows))
            case "bitwarden":
                let st = Core.ask("vault_status")
                let connected = st["bw_connected"] as? Bool == true
                let unlocked = st["bw_unlocked"] as? Bool == true
                let server = now["bitwarden_server"] as? String ?? "https://vault.bitwarden.com"
                let email = st["bw_email"] as? String ?? now["bitwarden_email"] as? String ?? ""
                var rows: [UIView] = [
                    Sheet.block(Core.word("Server URL"), Core.word("Sign in directly to Bitwarden or your own Vaultwarden server, with no extension"),
                                Sheet.choices([("https://vault.bitwarden.com", "Bitwarden US"), ("https://vault.bitwarden.eu", "Bitwarden EU")], server) { [weak sheet] in
                                    self.set("bitwarden_server", $0, sheet)
                                }),
                    Row(Look.globe, Core.word("Custom"), note: server) { [weak sheet] in
                        sheet?.ask(Core.word("Server URL"), nil, fields: [Self.plain("https://vault.example.org", server)], yes: Core.word("Save")) { said in
                            if let no = self.app.set("bitwarden_server", said[0]) { self.say(no, sheet) }
                            sheet?.refresh()
                        }
                    },
                ]
                if connected {
                    let desc = unlocked
                        ? Core.fill("Signed in as {email} ({n} logins)", ["email": email, "n": "\(st["bw_count"] as? Int ?? 0)"])
                        : Core.fill("Signed in as {email} (locked)", ["email": email])
                    rows.append(Sheet.block("Bitwarden", desc))
                    if unlocked {
                        rows.append(Row(Look.lock, Core.word("Show"), .chevron) { self.go(self.vaultList())() })
                        rows.append(Row(Look.reload, Core.word("Sync")) { [weak sheet] in
                            Core.later("bw_sync", [:], { $0 }) { r in
                                if r["ok"] as? Bool == true {
                                    self.say(Core.fill("Synced {n} logins from Bitwarden", ["n": "\(r["count"] as? Int ?? 0)"]), sheet)
                                } else {
                                    self.say("Bitwarden: \(r["error"] as? String ?? "")", sheet)
                                }
                                sheet?.refresh()
                            }
                        })
                        rows.append(Row(Look.lock, Core.word("Lock")) { [weak sheet] in _ = Core.ask("vault_lock"); sheet?.refresh() })
                    } else {
                        rows.append(Row(Look.lock, Core.word("Unlock")) { [weak sheet] in
                            let passField: (UITextField) -> Void = { $0.placeholder = Core.word("Master password"); $0.isSecureTextEntry = true; $0.autocapitalizationType = .none; $0.autocorrectionType = .no }
                            sheet?.ask(Core.word("Unlock Bitwarden"), nil, fields: [passField], yes: Core.word("Unlock")) { said in
                                Core.later("vault_unlock", ["keeper": "bitwarden", "password": said[0]], { $0 }) { r in
                                    if r["ok"] as? Bool == true { self.app.vault.opened(); sheet?.refresh() }
                                    else { self.say("Bitwarden: \(r["error"] as? String ?? "")", sheet) }
                                }
                            }
                        })
                    }
                    rows.append(Row(Look.close, Core.word("Sign out")) { [weak sheet] in _ = Core.ask("bw_logout"); self.app.vault.keepPasskeyKey(); self.say(Core.word("Signed out of Bitwarden"), sheet); sheet?.refresh() })
                } else {
                    rows.append(Row(Look.lock, Core.word("Sign in"), note: Core.word("Your master password stays on this device. Only a proof of it is sent to sign in.")) { [weak sheet] in
                        let passField: (UITextField) -> Void = { $0.placeholder = Core.word("Master password"); $0.isSecureTextEntry = true; $0.autocapitalizationType = .none; $0.autocorrectionType = .no }
                        sheet?.ask("Bitwarden / Vaultwarden", nil, fields: [Self.plain("you@example.com", email), passField], yes: Core.word("Sign in")) { said in
                            self.iosBitwardenLogin(server: server, email: said[0], password: said[1], twoFactor: nil, sheet: sheet)
                        }
                    })
                }
                rows.append(toggle(Core.word("Ask for the master password for passkeys"),
                                   Core.word("Off, your yes is enough, even while Bitwarden is locked: its key is then kept in this device's keyring"), "passkey_password", sheet))
                cards.append(Sheet.card(rows))
            default:
                cards.append(Sheet.card([
                    Sheet.block(Core.word("Who keeps your passwords"), Core.fill("Your phone fills them in from the password manager chosen in its settings. {app} keeps none.", [:])),
                    Row(Look.settings, Core.word("Open the phone's settings")) { ASSettingsHelper.openCredentialProviderAppSettings { _ in } },
                ]))
            }
            return cards
        }
    }

    private func iosBitwardenLogin(server: String, email: String, password: String, twoFactor: (Int, String)?, sheet: Sheet?) {
        var req: [String: Any] = ["server": server, "email": email, "password": password]
        if let tf = twoFactor {
            req["two_factor_provider"] = tf.0
            req["two_factor_token"] = tf.1
        }
        Core.later("bw_login", req, { $0 }) { r in
            if r["ok"] as? Bool == true {
                self.app.vault.opened()
                self.say(Core.fill("Signed in to Bitwarden ({n} logins)", ["n": "\(r["count"] as? Int ?? 0)"]), sheet)
                sheet?.refresh()
            } else if let list = r["two_factor"] as? [[String: Any]], let prov = list.first?["id"] as? Int {
                sheet?.ask(Core.word("Two-factor code"), nil, fields: [Self.plain("123456", "")], yes: Core.word("Verify")) { said in
                    self.iosBitwardenLogin(server: server, email: email, password: password, twoFactor: (prov, said[0]), sheet: sheet)
                }
            } else {
                self.say("Bitwarden: \(r["error"] as? String ?? "")", sheet)
            }
        }
    }

    private func vaultList(behind backLabel: (() -> String)? = nil) -> Sheet {
        var searchQuery = ""
        var filter = "all"
        return Sheet({ Core.word("Passwords") }, behind: backLabel ?? behind) { [self] sheet in
            let keeper = app.prefs["passwords"] as? String ?? "browser"
            if keeper == "browser" { _ = app.vault.ensureSelfOpen() }
            let res = Core.ask("vault_search", ["text": searchQuery])
            let locked = res["locked"] as? Bool ?? false
            let items = res["items"] as? [[String: Any]] ?? []
            let st = Core.ask("vault_status")
            let hr = st["health"] as? [String: Any]
            let total = hr?["total"] as? Int ?? items.count
            let weakCount = hr?["weak"] as? Int ?? 0
            let reusedCount = hr?["reused"] as? Int ?? 0
            let breachedCount = app.vault.breaches.values.filter { $0 > 0 }.count
            var healthParts = [Core.fill("{n} saved logins", ["n": "\(total)"])]
            if weakCount > 0 { healthParts.append(Core.fill("{n} weak", ["n": "\(weakCount)"])) }
            if reusedCount > 0 { healthParts.append(Core.fill("{n} reused", ["n": "\(reusedCount)"])) }
            if breachedCount > 0 { healthParts.append("Breached (\(breachedCount))") }

            var topRows: [UIView] = []
            if !locked {
                topRows.append(Sheet.block(Core.word("Passwords"), healthParts.joined(separator: " · ")))
                topRows.append(Row(Look.plus, Core.word("Add login")) { [weak sheet] in
                    let gen = Core.ask("vault_generate", ["length": 20])["password"] as? String ?? ""
                    sheet?.ask(Core.word("Add login"), nil, fields: [
                        Self.plain("Site URL (https://...)", ""),
                        Self.plain("Name", "", .default),
                        Self.plain("Username", "", .emailAddress),
                        Self.plain(Core.word("Password"), gen, .default),
                        Self.plain("TOTP secret (optional)", "", .default),
                        Self.plain("Notes", "", .default),
                    ], yes: Core.word("Save")) { said in
                        let url = said[0]
                        let host = Core.ask("host", ["url": url])["text"] as? String ?? ""
                        let name = said[1].isEmpty ? host : said[1]
                        Core.later("vault_save", [
                            "url": url, "name": name, "user": said[2], "pass": said[3], "totp": said[4], "notes": said[5],
                        ], { $0 }) { r in
                            if r["ok"] as? Bool == true { self.say(Core.word("Saved to your vault"), sheet); sheet?.refresh() }
                            else { self.say((r["error"] as? String) ?? "Could not save", sheet) }
                        }
                    }
                })
                topRows.append(Row(Look.shield, Core.word("Check breaches (HIBP)"), note: Core.word("Uses k-anonymity (only a 5-char SHA-1 prefix is sent)")) { [weak sheet] in
                    self.say(Core.word("Thinking…"), sheet)
                    Core.later("vault_hibp_check", [:], { $0 }) { r in
                        if let err = r["error"] as? String {
                            self.say(err, sheet)
                            return
                        }
                        self.app.vault.breaches.removeAll()
                        if let map = r["results"] as? [String: Int] {
                            self.app.vault.breaches = map
                        }
                        let checked = r["checked"] as? Int ?? 0
                        let found = r["breached"] as? Int ?? 0
                        self.say(found > 0 ? "Checked \(checked) logins: \(found) breached" : "Checked \(checked) logins: no breaches found", sheet)
                        sheet?.refresh()
                    }
                })
            }
            topRows.append(Row(Look.key, Core.word("Generate")) {
                if let pw = Core.ask("vault_generate", ["length": 20])["password"] as? String { self.app.vault.copySecret(pw) }
            })
            if !locked && keeper == "bitwarden" {
                topRows.append(Row(Look.reload, Core.word("Sync")) { [weak sheet] in
                    Core.later("bw_sync", [:], { $0 }) { r in
                        if r["ok"] as? Bool == true {
                            self.say(Core.fill("Synced {n} logins from Bitwarden", ["n": "\(r["count"] as? Int ?? 0)"]), sheet)
                        } else {
                            self.say("Bitwarden: \(r["error"] as? String ?? "")", sheet)
                        }
                        sheet?.refresh()
                    }
                })
            }
            topRows.append(Row(Look.lock, Core.word("Lock")) { [weak sheet] in
                self.app.vault.breaches.removeAll()
                _ = Core.ask("vault_lock")
                self.say(Core.word("Vault locked"), sheet)
                sheet?.refresh()
            })

            if locked {
                return [Sheet.card(topRows), Sheet.card([
                    Row(Look.lock, Core.word("Vault is locked"), note: Core.word("Unlock in Settings › Passwords")) { [weak sheet] in
                        let passField: (UITextField) -> Void = { $0.placeholder = Core.word("Master password"); $0.isSecureTextEntry = true; $0.autocapitalizationType = .none; $0.autocorrectionType = .no }
                        sheet?.ask(Core.word("Unlock vault"), nil, fields: [passField], yes: Core.word("Unlock")) { said in
                            Core.later("vault_unlock", ["keeper": keeper, "password": said[0]], { $0 }) { r in
                                if r["ok"] as? Bool == true { if keeper == "bitwarden" { self.app.vault.opened() }; sheet?.refresh() }
                                else { self.say((r["error"] as? String) ?? "Failed", sheet) }
                            }
                        }
                    }
                ])]
            }

            let filterCard = Sheet.card([
                Row(Look.find, Core.word("Search"), note: searchQuery.isEmpty ? Core.word("Search passwords") : searchQuery) { [weak sheet] in
                    sheet?.ask(Core.word("Search passwords"), nil, fields: [Self.plain(Core.word("Search passwords"), searchQuery)], yes: Core.word("Search")) { said in
                        searchQuery = said[0]
                        sheet?.refresh()
                    }
                },
                Sheet.block(Core.word("Filter"), nil, Sheet.choices([
                    ("all", Core.word("All")),
                    ("weak", Core.word("Weak")),
                    ("reused", Core.word("Reused")),
                    ("totp", "2FA"),
                    ("passkey", Core.word("Passkey")),
                    ("breached", Core.word("Breached")),
                ], filter) { [weak sheet] v in
                    filter = v
                    sheet?.refresh()
                }),
            ])

            let rows: [UIView] = items.compactMap { one in
                let id = one["id"] as? String ?? ""
                let host = (one["host"] as? String ?? "").replacingOccurrences(of: "www.", with: "")
                let url = one["url"] as? String ?? ""
                let title = host.isEmpty ? (one["name"] as? String ?? "") : host
                let user = one["user"] as? String ?? ""
                let hasTotp = one["has_totp"] as? Bool ?? false
                let hasPasskey = one["has_passkey"] as? Bool ?? false
                let isWeak = one["is_weak"] as? Bool ?? false
                let isReused = one["is_reused"] as? Bool ?? false
                let breachCount = app.vault.breaches[id] ?? 0
                switch filter {
                case "weak": if !isWeak { return nil }
                case "reused": if !isReused { return nil }
                case "totp": if !hasTotp { return nil }
                case "passkey": if !hasPasskey { return nil }
                case "breached": if breachCount == 0 { return nil }
                default: break
                }
                var badges: [String] = []
                if !user.isEmpty { badges.append(user) }
                if hasTotp { badges.append("2FA") }
                if hasPasskey { badges.append(Core.word("Passkey")) }
                if isWeak { badges.append(Core.word("Weak")) }
                if isReused { badges.append(Core.word("Reused")) }
                if breachCount > 0 { badges.append("Breached (\(breachCount))") }
                let icon = breachCount > 0 ? Look.shield : hasPasskey ? Look.key : Look.lock
                return Row(icon, title, note: badges.isEmpty ? nil : badges.joined(separator: " · "), .chevron) { [weak sheet] in
                    self.go(self.vaultDetail(id: id, title: title, initialUrl: url, initialUser: user, parent: sheet))()
                }
            }
            if rows.isEmpty {
                return [Sheet.card(topRows), filterCard, Sheet.card([Sheet.block(Core.word("No saved passwords yet"), Core.word("Sign in to a site or add logins in your vault"))])]
            }
            return [Sheet.card(topRows), filterCard, Sheet.card(rows)]
        }
    }

    private func vaultDetail(id: String, title: String, initialUrl: String, initialUser: String, parent: Sheet?) -> Sheet {
        var revealed = false
        return Sheet({ title }, behind: { Core.word("Passwords") }) { [self] detail in
            let sec = Core.ask("vault_entry", ["id": id])
            let url = (sec["url"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? initialUrl
            let name = (sec["name"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? title
            let user = (sec["user"] as? String) ?? initialUser
            let pass = (sec["pass"] as? String) ?? ""
            let totp = (sec["totp"] as? String) ?? ""
            let notes = (sec["notes"] as? String) ?? ""
            let shownPass = revealed ? pass : String(repeating: "•", count: max(8, min(16, pass.count)))

            /// What was changed, told on the page it was changed on where it can't be kept.
            @MainActor func save(_ new: [String: String], _ on: Sheet?, then: @escaping () -> Void = {}) {
                guard !new.isEmpty else { return then() }
                Core.later("vault_save", ["id": id, "edit": true].merging(new) { $1 }, { $0 }) { [weak detail] r in
                    guard r["ok"] as? Bool == true else { return self.say((r["error"] as? String) ?? "Could not save", on) }
                    then()
                    self.say(Core.word("Saved to your vault"), detail)
                    detail?.refresh()
                    parent?.refresh()
                }
            }

            var info: [UIView] = []
            if !url.isEmpty { info.append(Sheet.block(Core.word("Site"), url)) }
            if !user.isEmpty { info.append(Sheet.block(Core.word("Username"), user)) }
            info.append(Sheet.block(Core.word("Password"), shownPass))
            if !totp.isEmpty { info.append(Sheet.block("2FA", nil, CodeLeft(id))) }
            if let bc = app.vault.breaches[id] {
                info.append(Sheet.block("HIBP", bc > 0 ? "Breached (\(bc))" : "Not found in known breaches"))
            }
            if !notes.isEmpty { info.append(Sheet.block(Core.word("Notes"), notes)) }

            var actions: [UIView] = [
                Row(Look.lock, Core.word(revealed ? "Hide password" : "Reveal password")) { [weak detail] in
                    revealed.toggle()
                    detail?.refresh()
                },
            ]
            if !user.isEmpty {
                actions.append(Row(Look.globe, Core.word("Copy Username")) { [weak detail] in
                    UIPasteboard.general.string = user
                    self.say(Core.word("Copied"), detail)
                })
            }
            actions.append(Row(Look.key, Core.word("Copy Password")) {
                if !pass.isEmpty { self.app.vault.copySecret(pass) }
            })
            if !totp.isEmpty {
                actions.append(Row(Look.shield, Core.word("Copy TOTP")) {
                    let live = Core.ask("vault_get", ["id": id])
                    if let code = live["totp"] as? String, !code.isEmpty {
                        self.app.vault.copySecret(code, saying: Core.fill("Copied. This code works for {n} more seconds.", ["n": "\(live["totp_ttl"] as? Int ?? 0)"]))
                    }
                })
            }
            actions.append(Row(Look.brush, Core.word("Edit login")) { [weak detail] in
                let was = [("url", url), ("name", name), ("user", user), ("pass", pass), ("totp", totp)]
                detail?.ask(Core.word("Edit login"), nil, fields: [
                    Self.plain("Site URL", url),
                    Self.plain("Name", name, .default),
                    Self.plain("Username", user, .emailAddress),
                    Self.plain("Password", pass, .default),
                    Self.plain("TOTP secret (optional)", totp, .default),
                ], yes: Core.word("Save")) { said in
                    // Only what was changed is said: the rest stays as it is kept, whatever has happened to it since.
                    // A field of one line shows what it is given without its lines, which is no change.
                    let shown = UITextField()
                    save(Dictionary(uniqueKeysWithValues: zip(was, said).compactMap { one, new in
                        shown.text = one.1
                        return new == shown.text ?? "" ? nil : (one.0, new)
                    }), detail)
                }
            })
            // Notes have lines, so they are written on a page of their own.
            actions.append(Row(Look.reader, Core.word("Notes"), .chevron) { [weak detail] in
                let text = UITextView()
                text.text = notes
                text.font = Look.font(.body)
                text.adjustsFontForContentSizeCategory = true
                text.textColor = Look.ink
                text.backgroundColor = .clear
                text.isScrollEnabled = false
                text.textContainerInset = .zero
                text.textContainer.lineFragmentPadding = 0
                text.accessibilityLabel = Core.word("Notes")
                text.heightAnchor.constraint(greaterThanOrEqualToConstant: 160).isActive = true
                self.go(Sheet({ Core.word("Notes") }, behind: { title }) { page in
                    [Sheet.card([Sheet.block(title, nil, text), Row(Look.check, Core.word("Save")) { [weak page] in
                        page?.view.endEditing(true)
                        save(text.text == notes ? [:] : ["notes": text.text ?? ""], page) { self.book?.popViewController(animated: true) }
                    }])]
                })()
            })
            actions.append(Row(Look.shield, Core.word("Check breaches (HIBP)")) { [weak detail] in
                guard !pass.isEmpty else { return }
                self.say(Core.word("Thinking…"), detail)
                Core.later("vault_hibp_check", ["password": pass], { $0 }) { r in
                    if let err = r["error"] as? String { self.say(err, detail); return }
                    let c = r["count"] as? Int ?? 0
                    self.app.vault.breaches[id] = c
                    self.say(c > 0 ? "Breached (\(c) times)" : "Not found in known breaches", detail)
                    detail?.refresh()
                    parent?.refresh()
                }
            })
            actions.append(Row(Look.close, Core.word("Delete")) { [weak detail] in
                detail?.ask(title, nil, fields: [], yes: Core.word("Delete"), destructive: true) { _ in
                    Core.later("vault_delete", ["id": id], { $0 }) { _ in
                        self.app.vault.breaches.removeValue(forKey: id)
                        self.book?.popViewController(animated: true)
                        parent?.refresh()
                    }
                }
            })
            return [Sheet.card(info), Sheet.card(actions)]
        }
    }

    private func syncSheet() -> Sheet {
        Sheet({ Core.word("Sync") }, behind: behind) { [self] sheet in
            let mode = app.prefs["sync_mode"] as? String ?? "off"
            let st = Core.ask("sync_status")
            let providers: [(String, String)] = [
                ("off", Core.word("Off")),
                ("folder", Core.word("Folder")),
                ("gdrive", "Google Drive"),
                ("onedrive", "OneDrive"),
                ("icloud", "iCloud+"),
                ("dropbox", "Dropbox"),
                ("webdav", Core.word("WebDAV")),
                ("sftp", "SSH / SFTP"),
                ("ftp", "FTP / FTPS"),
                ("smb", "SMB"),
                ("nfs", "NFS"),
            ]
            var cards: [UIView] = [
                Sheet.card([
                    Sheet.block(Core.word("Sync method"), Core.word("Encrypts bookmarks, keywords, hidden items and open tabs on this device before syncing"),
                                Sheet.choices(providers, mode) { [weak sheet] v in
                                    self.set("sync_mode", v, sheet)
                                })
                ])
            ]
            if mode != "off" {
                let inc = app.prefs["sync_include_vault"] as? Bool ?? false
                let ftpTls = app.prefs["sync_ftp_tls"] as? Bool ?? true
                let isOAuth = (mode == "gdrive" || mode == "onedrive" || mode == "dropbox")
                var rows: [UIView] = []
                if isOAuth {
                    let note = (st["oauth_connected"] as? Bool == true) ? "Connected" : Core.word("Sign in with OAuth PKCE or paste an access token. Only encrypted snapshots are uploaded.")
                    rows.append(Row(Look.globe, Core.word("Connect account"), note: note) { [weak sheet] in
                        let cid = self.app.prefs["sync_oauth_client_id"] as? String ?? ""
                        DispatchQueue.global(qos: .userInitiated).async {
                            let r = Core.ask("sync_oauth_start", ["provider": mode, "client_id": cid])
                            DispatchQueue.main.async {
                                if let auth = r["auth_url"] as? String, let u = URL(string: auth) {
                                    UIApplication.shared.open(u)
                                } else {
                                    self.say((r["error"] as? String) ?? "OAuth error", sheet)
                                }
                            }
                        }
                    })
                }
                if mode == "ftp" {
                    rows.append(Row(nil, Core.word("Require FTPS (TLS)"), note: Core.word("Encrypt FTP control and data connections with TLS"), .on(ftpTls), setting: true) { [weak sheet] in
                        self.set("sync_ftp_tls", !ftpTls, sheet)
                    })
                }
                rows.append(Row(nil, Core.word("Include encrypted vault"), note: Core.word("Sync vault.enc alongside bookmarks. It stays encrypted with your master password"), .on(inc), setting: true) { [weak sheet] in
                    self.set("sync_include_vault", !inc, sheet)
                })
                let interval = "\(app.prefs["sync_interval_minutes"] as? Int ?? 0)"
                rows.append(Sheet.block(Core.word("Auto-sync"), Core.word("Automatically sync on a schedule while the browser is open"),
                                        Sheet.choices([("0", Core.word("Off")), ("5", "5m"), ("15", "15m"), ("30", "30m"), ("60", "60m")], interval) { [weak sheet] v in
                                            self.set("sync_interval_minutes", Int(v) ?? 0, sheet)
                                        }))
                rows.append(Row(Look.lock, Core.word("Setup"), note: (st["configured"] as? Bool == true) ? (st["device_name"] as? String) : Core.word("Use any synced folder (Syncthing, Nextcloud, Drive) or a self-hosted WebDAV server.")) { [weak sheet] in
                    let defaultIcloud = (mode == "icloud") ? (FileManager.default.url(forUbiquityContainerIdentifier: nil)?.appendingPathComponent("Documents/AntarjalaSync").path ?? "") : ""
                    let fields: [(UITextField) -> Void]
                    switch mode {
                    case "folder", "icloud":
                        let cur = (self.app.prefs["sync_folder"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? defaultIcloud
                        fields = [Self.plain("/path/to/synced-folder", cur), { $0.placeholder = "Passphrase"; $0.isSecureTextEntry = true }]
                    case "gdrive", "onedrive", "dropbox":
                        fields = [Self.plain("OAuth Client ID", self.app.prefs["sync_oauth_client_id"] as? String ?? ""), { $0.placeholder = "Access token (optional)"; $0.isSecureTextEntry = true }, { $0.placeholder = "Passphrase"; $0.isSecureTextEntry = true }]
                    case "sftp", "ftp":
                        let pstr = (self.app.prefs["sync_nas_port"] as? Int).flatMap { $0 == 0 ? nil : String($0) } ?? ""
                        fields = [Self.plain("Host", self.app.prefs["sync_nas_host"] as? String ?? ""), Self.plain(mode == "sftp" ? "Port (22)" : "Port (21)", pstr), Self.plain("Username", self.app.prefs["sync_nas_user"] as? String ?? ""), { $0.placeholder = "Password"; $0.isSecureTextEntry = true }, Self.plain("Remote path", self.app.prefs["sync_nas_path"] as? String ?? ""), { $0.placeholder = "Passphrase"; $0.isSecureTextEntry = true }]
                    case "smb":
                        fields = [Self.plain("Host", self.app.prefs["sync_nas_host"] as? String ?? ""), Self.plain("Share", self.app.prefs["sync_nas_share"] as? String ?? ""), Self.plain("Username", self.app.prefs["sync_nas_user"] as? String ?? ""), { $0.placeholder = "Password"; $0.isSecureTextEntry = true }, Self.plain("Path / mount", self.app.prefs["sync_nas_path"] as? String ?? ""), { $0.placeholder = "Passphrase"; $0.isSecureTextEntry = true }]
                    case "nfs":
                        fields = [Self.plain("Host", self.app.prefs["sync_nas_host"] as? String ?? ""), Self.plain("Export", self.app.prefs["sync_nas_share"] as? String ?? ""), Self.plain("Mount path", self.app.prefs["sync_nas_path"] as? String ?? ""), { $0.placeholder = "Passphrase"; $0.isSecureTextEntry = true }]
                    default:
                        fields = [Self.plain("https://nas.example.com/dav", self.app.prefs["sync_webdav_url"] as? String ?? ""), Self.plain("Username", self.app.prefs["sync_webdav_user"] as? String ?? ""), { $0.placeholder = "Password"; $0.isSecureTextEntry = true }, { $0.placeholder = "Passphrase"; $0.isSecureTextEntry = true }]
                    }
                    sheet?.ask(Core.word("Sync"), fields: fields, yes: Core.word("Save & sync")) { said in
                        var args: [String: Any] = ["mode": mode, "include_vault": inc, "ftp_tls": ftpTls]
                        switch mode {
                        case "folder", "icloud": args["folder"] = said[0]; args["passphrase"] = said[1]
                        case "gdrive", "onedrive", "dropbox": args["oauth_client_id"] = said[0]; args["oauth_token"] = said[1]; args["passphrase"] = said[2]
                        case "sftp", "ftp": args["nas_host"] = said[0]; args["nas_port"] = Int(said[1]) ?? 0; args["nas_user"] = said[2]; args["nas_pass"] = said[3]; args["nas_path"] = said[4]; args["passphrase"] = said[5]
                        case "smb": args["nas_host"] = said[0]; args["nas_share"] = said[1]; args["nas_user"] = said[2]; args["nas_pass"] = said[3]; args["nas_path"] = said[4]; args["passphrase"] = said[5]
                        case "nfs": args["nas_host"] = said[0]; args["nas_share"] = said[1]; args["nas_path"] = said[2]; args["passphrase"] = said[3]
                        default: args["webdav_url"] = said[0]; args["webdav_user"] = said[1]; args["webdav_pass"] = said[2]; args["passphrase"] = said[3]
                        }
                        DispatchQueue.global(qos: .userInitiated).async {
                            let r = Core.ask("sync_configure", args)
                            let sr = r["error"] == nil ? Core.ask("sync_now") : r
                            DispatchQueue.main.async {
                                self.say((sr["error"] as? String) ?? Core.word("Sync complete"), sheet)
                                sheet?.refresh()
                            }
                        }
                    }
                })
                if st["configured"] as? Bool == true {
                    rows.append(Row(Look.reload, Core.word("Sync now")) { [weak sheet] in
                        DispatchQueue.global(qos: .userInitiated).async {
                            let sr = Core.ask("sync_now")
                            DispatchQueue.main.async {
                                self.say((sr["error"] as? String) ?? Core.word("Sync complete"), sheet)
                                sheet?.refresh()
                            }
                        }
                    })
                }
                rows.append(Row(Look.close, Core.word("Reset")) { [weak sheet] in
                    _ = Core.ask("sync_reset")
                    self.say(Core.word("Sync reset"), sheet)
                    sheet?.refresh()
                })
                cards.append(Sheet.card(rows))
            }
            return cards
        }
    }

    private func aiSheet() -> Sheet {
        Sheet({ Core.word("AI Assistant") }, behind: behind) { [self] sheet in
            let enabled = app.prefs["ai_enabled"] as? Bool ?? false
            let prov = app.prefs["ai_provider"] as? String ?? "ollama"
            var cards: [UIView] = [
                Sheet.card([
                    Row(nil, Core.word("Enable AI assistant"), note: Core.word("Summarize pages, ask questions, or tidy tabs. Off until switched on"), .on(enabled), setting: true) { [weak sheet] in
                        self.set("ai_enabled", !enabled, sheet)
                    }
                ])
            ]
            if enabled {
                cards.append(Sheet.card([
                    Sheet.block(Core.word("Provider"), Core.word("Run locally with Ollama or bring your own API key"),
                                Sheet.choices([("ollama", Core.word("Ollama (Local)")), ("gemini", "Gemini"), ("openai", "OpenAI"), ("anthropic", "Anthropic"), ("openrouter", "OpenRouter")], prov) { [weak sheet] v in
                                    self.set("ai_provider", v, sheet)
                                }),
                    Row(Look.spark, Core.word("Open AI Chat"), note: Core.word("Multi-turn chat across sites"), .chevron) {
                        self.go(AiChat(self.app))()
                    },
                    Row(Look.lock, Core.word("Connection"), note: app.prefs["ai_model"] as? String) { [weak sheet] in
                        sheet?.ask(Core.word("AI Assistant"), fields: [
                            Self.plain("http://127.0.0.1:11434", self.app.prefs["ai_endpoint"] as? String ?? ""),
                            Self.plain("llama3.2", self.app.prefs["ai_model"] as? String ?? ""),
                            { $0.placeholder = "API key"; $0.isSecureTextEntry = true },
                        ], yes: Core.word("Save")) { said in
                            self.app.set("ai_endpoint", said[0])
                            self.app.set("ai_model", said[1])
                            if !said[2].isEmpty { _ = Core.ask("ai_set_key", ["provider": prov, "key": said[2]]) }
                            self.say(Core.word("API key saved privately"), sheet)
                            sheet?.refresh()
                        }
                    },
                    Row(Look.spark, Core.word("Summarize page")) { [weak sheet] in
                        guard self.app.front.url != nil else { self.say(Core.word("No open web tabs to tidy"), sheet); return }
                        self.say(Core.word("Thinking…"), sheet)
                        self.app.pageText { title, url, text in
                            Core.later("ai_summarize", ["title": title, "url": url, "text": text], { $0 }) { r in
                                let msg = (r["answer"] as? String) ?? (r["error"] as? String) ?? ""
                                self.say(msg, sheet)
                            }
                        }
                    },
                    Row(Look.spark, Core.word("Ask")) { [weak sheet] in
                        sheet?.ask(Core.word("AI Assistant"), fields: [Self.plain(Core.word("Ask about this page…"), "")], yes: Core.word("Ask")) { said in
                            let q = said[0].trimmingCharacters(in: .whitespacesAndNewlines)
                            guard !q.isEmpty else { return }
                            self.say(Core.word("Thinking…"), sheet)
                            self.app.pageText { title, url, text in
                                let pages: [[String: String]] = url.isEmpty ? [] : [["title": title, "url": url, "text": text]]
                                Core.later("ai_ask", ["question": q, "pages": pages], { $0 }) { r in
                                    let msg = (r["answer"] as? String) ?? (r["error"] as? String) ?? ""
                                    self.say(msg, sheet)
                                }
                            }
                        }
                    },
                    Row(Look.halves, Core.word("Compare tabs")) { [weak sheet] in
                        let webTabs = self.app.tabs.filter { !$0.secret && ($0.url?.scheme == "http" || $0.url?.scheme == "https") }
                        guard !webTabs.isEmpty else { self.say(Core.word("No open web tabs to tidy"), sheet); return }
                        self.say(Core.word("Thinking…"), sheet)
                        let pages = webTabs.map { ["title": $0.title, "url": $0.url?.absoluteString ?? "", "text": "\($0.title)\n\($0.url?.absoluteString ?? "")"] }
                        Core.later("ai_compare", ["pages": pages], { $0 }) { r in
                            let msg = (r["answer"] as? String) ?? (r["error"] as? String) ?? ""
                            self.say(msg, sheet)
                        }
                    },
                    Row(Look.squares, Core.word("Tidy tabs")) { [weak sheet] in
                        let webTabs = self.app.tabs.filter { !$0.secret && ($0.url?.scheme == "http" || $0.url?.scheme == "https") }
                        guard !webTabs.isEmpty else { self.say(Core.word("No open web tabs to tidy"), sheet); return }
                        self.say(Core.word("Thinking…"), sheet)
                        let tabList = webTabs.enumerated().map { idx, t in ["id": idx + 1, "title": t.title, "url": t.url?.absoluteString ?? ""] as [String: Any] }
                        Core.later("ai_tidy_tabs", ["tabs": tabList], { $0 }) { r in
                            if let sugs = r["suggestions"] as? [[String: Any]] {
                                let lines = sugs.map { "• \($0["group"] as? String ?? ""): \($0["clean_title"] as? String ?? "")" }
                                self.say(lines.isEmpty ? Core.word("No open web tabs to tidy") : lines.joined(separator: "\n"), sheet)
                            } else {
                                self.say((r["error"] as? String) ?? "Error", sheet)
                            }
                        }
                    },
                ]))
            }
            return cards
        }
    }

    private func about() -> Sheet {
        Sheet({ Core.word("About") }, behind: behind) { _ in
            let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""
            return [Sheet.card([
                Sheet.block(Core.name + " " + version, Core.word(Core.name == "Jñānadvāra"
                    ? "“The door of knowledge”: a quiet web browser. Your phone's own web engine draws the pages."
                    : "“The net between”: a quiet web browser. Your phone's own web engine draws the pages.")),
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

/// Dedicated multi-turn AI chat page for iOS: persists conversation across sites,
/// extracts real page text from the active tab, and supports Summarize, Compare tabs, and Tidy tabs.
final class AiChat: Page, UITextFieldDelegate {
    private let app: Screen
    private let scopeControl = UISegmentedControl(items: [Core.word("This tab"), Core.word("All open tabs")])
    private let feed = UIScrollView(), thread = UIStackView()
    private let input = UITextField(), sendButton = UIButton(type: .system)
    private var busy = false

    init(_ app: Screen) {
        self.app = app
        super.init({ Core.word("AI Assistant") }, behind: { Core.word("Back") })
    }
    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        let enabled = app.prefs["ai_enabled"] as? Bool ?? false
        if !enabled {
            let emptyCard = Sheet.card([
                Sheet.block(Core.word("AI Assistant"), Core.word("Enable AI assistant in Settings › AI & Agent to summarize pages or ask questions.")),
                Row(Look.settings, Core.word("Open AI settings")) { [weak self] in
                    guard let self else { return }
                    self.dismiss(animated: true) { self.app.showSettings() }
                },
            ])
            let stack = UIStackView(arrangedSubviews: [heading, emptyCard])
            stack.axis = .vertical; stack.spacing = 16; stack.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(stack)
            let safe = view.safeAreaLayoutGuide
            NSLayoutConstraint.activate([
                stack.topAnchor.constraint(equalTo: back.bottomAnchor, constant: 8),
                stack.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 16),
                stack.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
            ])
            return
        }

        Look.fit(scopeControl)
        scopeControl.selectedSegmentIndex = 0
        let quick = UIStackView(arrangedSubviews: [
            quickButton(Core.word("Summarize")) { [weak self] in self?.runSummarize() },
            quickButton(Core.word("Compare tabs")) { [weak self] in self?.runCompare() },
            quickButton(Core.word("Tidy tabs")) { [weak self] in self?.runTidy() },
            quickButton(Core.word("Clear")) { [weak self] in self?.app.aiTurns.removeAll(); self?.renderThread() },
        ])
        quick.spacing = 8; quick.distribution = .fillEqually

        let header = UIStackView(arrangedSubviews: [heading, scopeControl, quick])
        header.axis = .vertical; header.spacing = 10; header.translatesAutoresizingMaskIntoConstraints = false

        thread.axis = .vertical; thread.spacing = 10; thread.translatesAutoresizingMaskIntoConstraints = false
        feed.addSubview(thread); feed.translatesAutoresizingMaskIntoConstraints = false

        input.placeholder = Core.word("Ask about this page…")
        input.backgroundColor = Look.wash; input.layer.cornerRadius = 16; input.textColor = Look.ink
        input.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 12, height: 1)); input.leftViewMode = .always
        input.returnKeyType = .send; input.delegate = self
        sendButton.setTitle(Core.word("Send"), for: .normal)
        sendButton.titleLabel?.font = Look.font(15, .semibold, .subheadline)
        sendButton.backgroundColor = Look.ink; sendButton.setTitleColor(Look.ground, for: .normal)
        sendButton.layer.cornerRadius = 14
        sendButton.contentEdgeInsets = UIEdgeInsets(top: 10, left: 16, bottom: 10, right: 16)
        sendButton.addAction(UIAction { [weak self] _ in self?.sendQuestion() }, for: .touchUpInside)

        let composer = UIStackView(arrangedSubviews: [input, sendButton])
        composer.spacing = 8; composer.alignment = .center; composer.translatesAutoresizingMaskIntoConstraints = false
        input.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch).isActive = true

        view.addSubview(header); view.addSubview(feed); view.addSubview(composer)
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            header.topAnchor.constraint(equalTo: back.bottomAnchor, constant: 4),
            header.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 16),
            header.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
            feed.topAnchor.constraint(equalTo: header.bottomAnchor, constant: 10),
            feed.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 16),
            feed.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
            feed.bottomAnchor.constraint(equalTo: composer.topAnchor, constant: -8),
            thread.topAnchor.constraint(equalTo: feed.contentLayoutGuide.topAnchor),
            thread.bottomAnchor.constraint(equalTo: feed.contentLayoutGuide.bottomAnchor),
            thread.leadingAnchor.constraint(equalTo: feed.frameLayoutGuide.leadingAnchor),
            thread.trailingAnchor.constraint(equalTo: feed.frameLayoutGuide.trailingAnchor),
            composer.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 12),
            composer.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -12),
            composer.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor, constant: -8),
        ])
        renderThread()
    }

    private func quickButton(_ title: String, _ act: @escaping () -> Void) -> UIButton {
        let b = UIButton(type: .system)
        b.setTitle(title, for: .normal)
        b.setTitleColor(Look.ink, for: .normal)
        b.titleLabel?.font = Look.font(.caption1)
        b.titleLabel?.adjustsFontSizeToFitWidth = true
        b.backgroundColor = Look.wash
        b.layer.cornerRadius = 12
        b.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch).isActive = true
        b.addAction(UIAction { _ in act() }, for: .touchUpInside)
        return b
    }

    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
        sendQuestion()
        return true
    }

    private var siteLabel: String {
        guard let url = app.front.url?.absoluteString, !url.isEmpty else { return Core.word("New tab") }
        let host = Core.ask("host", ["url": url])["text"] as? String ?? ""
        return host.replacingOccurrences(of: "www.", with: "")
    }

    private func setBusy(_ on: Bool) {
        busy = on
        sendButton.isEnabled = !on
        sendButton.alpha = on ? 0.45 : 1
    }

    private func renderThread() {
        thread.arrangedSubviews.forEach { $0.removeFromSuperview() }
        if app.aiTurns.isEmpty {
            let empty = UILabel()
            empty.text = Core.word("Ask about this page…")
            empty.textColor = Look.quiet
            empty.textAlignment = .center
            thread.addArrangedSubview(empty)
            return
        }
        for turn in app.aiTurns {
            let isUser = turn.role == "user"
            let box = UIStackView()
            box.axis = .vertical; box.spacing = 4
            box.isLayoutMarginsRelativeArrangement = true
            box.directionalLayoutMargins = .init(top: 10, leading: 14, bottom: 10, trailing: 14)
            box.backgroundColor = isUser ? Look.wash : Look.card
            box.layer.cornerRadius = 14
            if !turn.site.isEmpty {
                let s = UILabel(); s.text = turn.site; s.font = Look.font(.caption2); s.textColor = Look.quiet
                box.addArrangedSubview(s)
            }
            let body = UILabel(); body.text = turn.content; body.font = Look.font(.body); body.textColor = Look.ink; body.numberOfLines = 0
            box.addArrangedSubview(body)
            if !isUser {
                box.isUserInteractionEnabled = true
                box.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(copyTapped(_:))))
                box.accessibilityValue = turn.content
            }
            thread.addArrangedSubview(box)
        }
        DispatchQueue.main.async {
            let y = max(0, self.feed.contentSize.height - self.feed.bounds.height)
            self.feed.setContentOffset(CGPoint(x: 0, y: y), animated: true)
        }
    }

    @objc private func copyTapped(_ g: UITapGestureRecognizer) {
        if let text = g.view?.accessibilityValue {
            UIPasteboard.general.string = text
            Note.show(Core.word("Copied"), in: view, above: view.safeAreaLayoutGuide.bottomAnchor)
        }
    }

    private func pagesPayload(title: String, url: String, text: String, forceAll: Bool = false) -> [[String: String]] {
        if forceAll || scopeControl.selectedSegmentIndex == 1 {
            return app.tabs.filter { !$0.secret && ($0.url?.scheme == "http" || $0.url?.scheme == "https") }.map { t in
                let isFront = t === app.front || t.url?.absoluteString == url
                return ["title": isFront ? title : t.title, "url": isFront ? url : (t.url?.absoluteString ?? ""), "text": isFront ? text : "\(t.title)\n\(t.url?.absoluteString ?? "")"]
            }
        }
        return url.isEmpty ? [] : [["title": title, "url": url, "text": text]]
    }

    private func sendQuestion() {
        guard !busy, let q = input.text?.trimmingCharacters(in: .whitespacesAndNewlines), !q.isEmpty else { return }
        input.text = ""
        let site = siteLabel
        let hist = app.aiTurns.suffix(12).map { ["role": $0.role, "content": $0.content, "site": $0.site] }
        app.aiTurns.append(.init(role: "user", content: q, site: site))
        renderThread(); setBusy(true)
        app.pageText { [weak self] title, url, text in
            guard let self else { return }
            let pages = self.pagesPayload(title: title, url: url, text: text)
            Core.later("ai_ask", ["question": q, "history": hist, "pages": pages], { $0 }) { r in
                let reply = (r["answer"] as? String) ?? (r["error"] as? String) ?? "Error"
                self.app.aiTurns.append(.init(role: "assistant", content: reply, site: site))
                self.setBusy(false); self.renderThread()
            }
        }
    }

    private func runSummarize() {
        guard !busy, app.front.url != nil else {
            Note.show(Core.word("No open web tabs to tidy"), in: view, above: view.safeAreaLayoutGuide.bottomAnchor)
            return
        }
        let site = siteLabel
        app.aiTurns.append(.init(role: "user", content: Core.word("Summarize page"), site: site))
        renderThread(); setBusy(true)
        app.pageText { [weak self] title, url, text in
            guard let self else { return }
            Core.later("ai_summarize", ["title": title, "url": url, "text": text], { $0 }) { r in
                let reply = (r["answer"] as? String) ?? (r["error"] as? String) ?? "Error"
                self.app.aiTurns.append(.init(role: "assistant", content: reply, site: site))
                self.setBusy(false); self.renderThread()
            }
        }
    }

    private func runCompare() {
        guard !busy else { return }
        let site = Core.word("All open tabs")
        app.aiTurns.append(.init(role: "user", content: Core.word("Compare tabs"), site: site))
        renderThread(); setBusy(true)
        app.pageText { [weak self] title, url, text in
            guard let self else { return }
            let pages = self.pagesPayload(title: title, url: url, text: text, forceAll: true)
            guard !pages.isEmpty else {
                self.app.aiTurns.append(.init(role: "assistant", content: Core.word("No open web tabs to tidy"), site: site))
                self.setBusy(false); self.renderThread(); return
            }
            Core.later("ai_compare", ["pages": pages], { $0 }) { r in
                let reply = (r["answer"] as? String) ?? (r["error"] as? String) ?? "Error"
                self.app.aiTurns.append(.init(role: "assistant", content: reply, site: site))
                self.setBusy(false); self.renderThread()
            }
        }
    }

    private func runTidy() {
        guard !busy else { return }
        let webTabs = app.tabs.filter { !$0.secret && ($0.url?.scheme == "http" || $0.url?.scheme == "https") }
        guard !webTabs.isEmpty else {
            Note.show(Core.word("No open web tabs to tidy"), in: view, above: view.safeAreaLayoutGuide.bottomAnchor)
            return
        }
        let site = Core.word("All open tabs")
        app.aiTurns.append(.init(role: "user", content: Core.word("Tidy tabs"), site: site))
        renderThread(); setBusy(true)
        let list = webTabs.enumerated().map { idx, t in ["id": idx + 1, "title": t.title, "url": t.url?.absoluteString ?? ""] as [String: Any] }
        Core.later("ai_tidy_tabs", ["tabs": list], { $0 }) { r in
            let msg: String
            if let sugs = r["suggestions"] as? [[String: Any]] {
                let lines = sugs.map { "• \($0["group"] as? String ?? ""): \($0["clean_title"] as? String ?? "")" }
                msg = lines.isEmpty ? Core.word("No open web tabs to tidy") : lines.joined(separator: "\n")
            } else {
                msg = (r["error"] as? String) ?? "Error"
            }
            self.app.aiTurns.append(.init(role: "assistant", content: msg, site: site))
            self.setBusy(false); self.renderThread()
        }
    }
}

/// The two-factor code and the time it has left. Asking for it keeps the vault from locking itself, so it stops after two minutes.
final class CodeLeft: UILabel {
    static var stays: TimeInterval = 120
    private let id: String
    private var tick: Timer?, until = Date.distantPast
    private(set) var late = false

    init(_ id: String) {
        self.id = id
        super.init(frame: .zero)
        adjustsFontForContentSizeCategory = true
        numberOfLines = 0
        textColor = Look.ink
        accessibilityTraits.insert(.updatesFrequently)
    }
    required init?(coder: NSCoder) { fatalError() }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        tick?.invalidate()
        guard window != nil else { return }
        until = .now.addingTimeInterval(Self.stays)
        let each = Timer(timeInterval: 1, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.show() } }
        RunLoop.main.add(each, forMode: .common)   // also while the page is scrolled
        tick = each
        show()
    }

    private func show() {
        let live = Date.now < until ? Core.ask("vault_get", ["id": id]) : [:]
        // The numbers keep their places from one second to the next.
        let size = UIFontMetrics(forTextStyle: .title3).scaledFont(for: .monospacedDigitSystemFont(ofSize: 20, weight: .regular), compatibleWith: Look.sized)
        guard let code = live["totp"] as? String, !code.isEmpty else {
            tick?.invalidate()
            late = false
            attributedText = NSAttributedString(string: "•••••• ", attributes: [.font: size])
            accessibilityLabel = "2FA"
            return
        }
        let left = live["totp_ttl"] as? Int ?? 0, time = Core.fill("{n} s", ["n": "\(left)"]), half = code.count / 2
        late = left <= 5
        // Held left to right: in a language read from the right, the two halves would change places.
        let all = NSMutableAttributedString(string: "\u{2066}\(code.prefix(half)) \(code.dropFirst(half))\u{2069}   ", attributes: [.font: size, .foregroundColor: Look.ink])
        all.append(NSAttributedString(string: time, attributes: [.font: size, .foregroundColor: late ? Look.alarm : Look.quiet]))
        attributedText = all
        accessibilityLabel = code.map(String.init).joined(separator: " ") + ", " + time
    }
}

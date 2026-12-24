import UIKit

/// The menu of the page in front, as a sheet from below: what one does with the page, then where one goes.
final class Menu: UIViewController {
    private let app: Screen
    private let room = UIScrollView(), all = UIStackView()

    init(_ app: Screen) {
        self.app = app
        super.init(nibName: nil, bundle: nil)
        modalPresentationStyle = .pageSheet
        overrideUserInterfaceStyle = app.traitCollection.userInterfaceStyle
        guard let sheet = sheetPresentationController else { return }
        sheet.detents = [.custom { [weak self] at in self.map { min(at.maximumDetentValue, $0.tall()) } }]
        sheet.prefersGrabberVisible = true
        sheet.preferredCornerRadius = 32
        sheet.prefersEdgeAttachedInCompactHeight = true
    }
    required init?(coder: NSCoder) { fatalError() }

    /// Its own height, without the room under it, which the sheet adds.
    private func tall() -> CGFloat {
        let wide = view.bounds.width > 0 ? view.bounds.width : app.view.bounds.width
        return ceil(all.systemLayoutSizeFitting(CGSize(width: wide, height: 0), withHorizontalFittingPriority: .required, verticalFittingPriority: .fittingSizeLevel).height) + 24
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = Look.ground
        view.accessibilityLabel = Core.word("Menu")
        all.axis = .vertical
        fill()
        for (part, home) in [(room, view!), (all, room)] as [(UIView, UIView)] { part.translatesAutoresizingMaskIntoConstraints = false; home.addSubview(part) }
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            room.topAnchor.constraint(equalTo: view.topAnchor, constant: 24),
            room.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            room.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            room.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            all.topAnchor.constraint(equalTo: room.contentLayoutGuide.topAnchor),
            all.bottomAnchor.constraint(equalTo: room.contentLayoutGuide.bottomAnchor),
            all.leadingAnchor.constraint(equalTo: room.frameLayoutGuide.leadingAnchor),
            all.trailingAnchor.constraint(equalTo: room.frameLayoutGuide.trailingAnchor),
        ])
    }

    /// Once the sheet is away, so that what comes next has the screen.
    private func then(_ act: @escaping () -> Void) -> () -> Void {
        { [weak self] in self?.presentingViewController?.dismiss(animated: true, completion: act) }
    }

    private func fill() {
        all.arrangedSubviews.forEach { $0.removeFromSuperview() }
        if let url = app.url, app.front.lost == nil, url.scheme == "http" || url.scheme == "https" { page(url) }
        for (icon, word, open) in [(Look.bookmark, Core.word("Bookmarks"), Shelf.Kind.bookmarks), (Look.history, Core.word("History"), .history), (Look.downloads, Core.word("Downloads"), .downloads)] {
            all.addArrangedSubview(Row(icon, word, .none, then { [app] in app.show(open) }))
        }
        let keeper = app.prefs["passwords"] as? String ?? "browser"
        if keeper == "browser" || keeper == "bitwarden" {
            all.addArrangedSubview(Row(Look.lock, Core.word("Passwords"), .none, then { [app] in app.showPasswords() }))
        }
        if app.prefs["ai_enabled"] as? Bool == true {
            all.addArrangedSubview(Row(UIImage(systemName: "sparkles"), Core.word("AI Assistant"), .none, then { [app] in app.showAiChat() }))
        }
        all.addArrangedSubview(Row(Look.settings, Core.word("Settings"), .none, then { [app] in app.showSettings() }))
    }

    private func page(_ url: URL) {
        let at = url.absoluteString, site = Core.ask("site", ["url": at])
        all.addArrangedSubview(head(url))

        let can = app.page?.canGoForward ?? false, marked = site["marked"] as? Bool ?? false
        let tools: [(UIImage, String, Bool, Bool, () -> Void)] = [
            (Look.reload, Core.word("Reload"), true, false, then { [app] in app.again() }),
            (Look.forward, Core.word("Forward"), can, false, then { [app] in _ = app.page?.goForward() }),
            (marked ? Look.bookmarked : Look.bookmark, Core.word("Bookmark"), true, marked, then { [app] in app.bookmark(!marked) }),
            (Look.share, Core.word("Share"), true, false, then { [app] in app.share() }),
        ]
        // Four in a line; two by two when the words need the room.
        let big = traitCollection.preferredContentSizeCategory.isAccessibilityCategory || app.traitCollection.preferredContentSizeCategory.isAccessibilityCategory
        let lines = UIStackView()
        lines.axis = .vertical
        lines.spacing = 8
        for from in stride(from: 0, to: 4, by: big ? 2 : 4) {
            let line = UIStackView(arrangedSubviews: tools[from..<(from + (big ? 2 : 4))].map { Tool($0.0, $0.1, can: $0.2, on: $0.3, $0.4) })
            line.distribution = .fillEqually
            line.spacing = 8
            lines.addArrangedSubview(line)
        }
        all.addArrangedSubview(inset(lines, top: 0, bottom: 8))

        all.addArrangedSubview(Row(Look.find, Core.word("Find on page"), .none, then { [app] in app.find() }))
        all.addArrangedSubview(Row(Look.reader, Core.word("Reading mode"), .check(app.front.reading), then { [app] in app.read() }))
        for (icon, word, what) in [(Look.shield, Core.word("Block ads and trackers"), "shield"), (Look.moon, Core.word("Darken this site"), "dusk")] {
            let on = site[what] as? Bool ?? false
            var row: Row!
            row = Row(icon, word, .on(on)) { [weak self] in
                guard let self, let shown = row.toggle else { return }
                let now = self.app.turn(what, !shown.on)
                UIView.animate(withDuration: 0.2) { shown.on = now; shown.layoutIfNeeded() }
                row.accessibilityValue = now ? "1" : "0"
            }
            all.addArrangedSubview(row)
        }
        all.addArrangedSubview(hairline(above: 8, side: 16))
    }

    /// Whose page it is: the name that counts in bold, and whether the way to it is closed to others.
    private func head(_ url: URL) -> UIView {
        let badge = Badge(), name = UILabel(), way = UILabel(), lock = Row.image(Look.smallLock, Look.quiet)
        badge.show(url.absoluteString, app.front.title)
        name.attributedText = Self.named(Core.ask("host", ["url": url.absoluteString])["text"] as? String ?? "", .body)
        name.adjustsFontForContentSizeCategory = true
        name.numberOfLines = 0
        name.textAlignment = effective == .rightToLeft ? .right : .left
        let closed = url.scheme == "https" && app.page?.hasOnlySecureContent ?? false
        way.text = closed ? Core.word("Secure connection") : Core.word("Not secure")
        way.font = Look.font(.footnote)
        way.adjustsFontForContentSizeCategory = true
        way.numberOfLines = 0
        way.textColor = Look.quiet
        lock.isHidden = !closed
        let below = UIStackView(arrangedSubviews: [lock, way])
        below.spacing = 4
        below.alignment = .center
        let words = UIStackView(arrangedSubviews: [name, below])
        words.axis = .vertical
        let line = UIStackView(arrangedSubviews: [badge, words])
        line.spacing = 16
        line.alignment = .center
        line.isAccessibilityElement = true
        line.accessibilityLabel = [name.text, way.text].compactMap { $0 }.joined(separator: ", ")
        line.accessibilityTraits = .header
        return inset(line, top: 0, bottom: 16)
    }

    private var effective: UIUserInterfaceLayoutDirection { app.view.effectiveUserInterfaceLayoutDirection }

    /// "notes." quiet, "fieldnotes.example" bold: the end of a name says whose it is.
    static func named(_ host: String, _ style: UIFont.TextStyle, _ size: UIContentSizeCategory? = nil) -> NSAttributedString {
        let fit = UITraitCollection(preferredContentSizeCategory: size ?? Look.size)
        let plain = UIFont.preferredFont(forTextStyle: style, compatibleWith: fit)
        let bold = UIFont.systemFont(ofSize: plain.pointSize, weight: .semibold)
        let parts = host.split(separator: "."), n = parts.count
        let digits = parts.allSatisfy { Int($0) != nil }
        let keep = digits || n < 3 ? n : parts[n - 1].count == 2 && parts[n - 2].count <= 3 ? 3 : 2
        let own = parts.suffix(keep).joined(separator: ".")
        let all = NSMutableAttributedString(string: String(host.dropLast(own.count)), attributes: [.font: plain, .foregroundColor: Look.quiet])
        all.append(NSAttributedString(string: own, attributes: [.font: bold, .foregroundColor: Look.ink]))
        return all
    }

    private func inset(_ part: UIView, top: CGFloat, bottom: CGFloat) -> UIView {
        let room = UIStackView(arrangedSubviews: [part])
        room.isLayoutMarginsRelativeArrangement = true
        room.insetsLayoutMarginsFromSafeArea = false
        room.directionalLayoutMargins = .init(top: top, leading: 16, bottom: bottom, trailing: 16)
        return room
    }

    /// A press with its picture over its name.
    private final class Tool: UIControl {
        init(_ icon: UIImage, _ word: String, can: Bool, on: Bool, _ act: @escaping () -> Void) {
            super.init(frame: .zero)
            let picture = Row.image(icon, Look.ink), name = UILabel()
            name.text = word
            name.font = Look.font(.caption1)
            name.adjustsFontForContentSizeCategory = true
            name.adjustsFontSizeToFitWidth = true
            name.minimumScaleFactor = 0.7
            name.textColor = Look.ink
            name.textAlignment = .center
            let both = UIStackView(arrangedSubviews: [picture, name])
            both.axis = .vertical
            both.alignment = .center
            both.spacing = 4
            both.isUserInteractionEnabled = false
            both.translatesAutoresizingMaskIntoConstraints = false
            addSubview(both)
            NSLayoutConstraint.activate([
                heightAnchor.constraint(greaterThanOrEqualToConstant: 64),
                both.centerYAnchor.constraint(equalTo: centerYAnchor),
                both.topAnchor.constraint(greaterThanOrEqualTo: topAnchor, constant: 8),
                both.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4),
                both.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            ])
            backgroundColor = Look.wash
            layer.cornerRadius = Look.corner
            isEnabled = can
            both.alpha = can ? 1 : 0.4
            isAccessibilityElement = true
            accessibilityLabel = word
            accessibilityTraits = on ? [.button, .selected] : can ? .button : [.button, .notEnabled]
            addAction(UIAction { _ in act() }, for: .touchUpInside)
        }
        required init?(coder: NSCoder) { fatalError() }
        override var isHighlighted: Bool { didSet { alpha = isHighlighted ? 0.5 : 1 } }
    }
}

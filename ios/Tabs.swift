import CryptoKit
import UIKit
import WebKit

/// One tab. Only the one in front and the two before it keep a live page; the rest keep the address, the picture
/// and, until the app is closed, the way back.
@MainActor
final class Tab {
    let secret: Bool
    var kept: [String: Any]            // as session.json has it, with what only the desktop uses
    var url: URL?
    var title = ""
    var view: WKWebView?
    var way: Any?                      // WebKit's own note of the page and its history, while there is no view
    var waiting = false                // for the ad blocker, before the first load
    var shown = false                  // the page has something to show
    var lost: URL?, why = ""           // the address that could not be opened, and the reason
    var died = false
    var posing = false                 // its picture is being taken
    var used = 0
    var watching: [NSKeyValueObservation] = []
    var hem: NSLayoutConstraint?       // where its page ends
    var deaths = 0, fell = Date.distantPast   // how often in a row its page stopped, and when last
    var reading = false, dusky = false // the article alone; darkened by us
    var child = false                  // opened by a page
    var owed = false                   // its visit, until there is a title

    init(secret: Bool = false, kept: [String: Any] = [:]) {
        self.secret = secret
        self.kept = kept
        url = (kept["url"] as? String).flatMap { $0.isEmpty ? nil : URL(string: $0) }
        title = kept["title"] as? String ?? ""
    }

    var blank: Bool { url == nil && view == nil }

    var name: String {
        if blank { return Core.word("New tab") }
        return title.isEmpty ? Core.ask("host", ["url": url?.absoluteString ?? ""])["text"] as? String ?? "" : title
    }

    var saved: [String: Any] {
        kept.merging(["url": url?.absoluteString ?? "", "title": title, "private": secret]) { $1 }
    }

    // A picture is kept beside the caches, so the grid is not bare after a start. A private tab's never is.
    private static let shelf: URL = {
        let dir = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("tabs")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }()
    private static let writer = DispatchQueue(label: "pictures", qos: .utility)
    private var file: String? {
        guard !secret, let url else { return nil }
        return SHA256.hash(data: Data(url.absoluteString.utf8)).prefix(16).map { String(format: "%02x", $0) }.joined()
    }
    private var own: UIImage?   // a private tab's picture is nowhere but here
    /// As many as the grid shows at once, and some around them; the system empties it when memory is short.
    private static let held: NSCache<NSString, UIImage> = { let held = NSCache<NSString, UIImage>(); held.totalCostLimit = 48 << 20; return held }()

    private static func hold(_ image: UIImage, _ file: String) {
        held.setObject(image, forKey: file as NSString, cost: Int(image.size.width * image.size.height * image.scale * image.scale * 4))
    }

    /// The picture, if it is at hand.
    var picture: UIImage? {
        get { own ?? file.flatMap { Self.held.object(forKey: $0 as NSString) } }
        set {
            guard let newValue else { return }
            guard let file else { own = newValue; return }
            Self.hold(newValue, file)
            let to = Self.shelf.appendingPathComponent(file)
            Self.writer.async { try? newValue.jpegData(compressionQuality: 0.7)?.write(to: to, options: .atomic) }
        }
    }

    /// The picture from the disk, read and unpacked away from the screen's own work.
    func fetch(_ then: @escaping (UIImage?) -> Void) {
        guard let file else { return then(nil) }
        let from = Self.shelf.appendingPathComponent(file).path
        DispatchQueue.global(qos: .userInitiated).async {
            let image = UIImage(contentsOfFile: from)?.preparingForDisplay()
            DispatchQueue.main.async {
                if let image { Self.hold(image, file) }
                then(image)
            }
        }
    }

    static func tidy(_ tabs: [Tab]) {
        let keep = Set(tabs.compactMap(\.file))
        writer.async {
            for name in (try? FileManager.default.contentsOfDirectory(atPath: shelf.path)) ?? [] where !keep.contains(name) {
                try? FileManager.default.removeItem(at: shelf.appendingPathComponent(name))
            }
        }
    }
}

/// The open tabs, as pictures. Its bar lies where the page's does: New tab where Back was, Done where the count was.
final class Grid: UIView, UICollectionViewDelegate {
    var tabs: () -> [Tab] = { [] }
    var front: () -> Tab? = { nil }
    var onOpen: (Tab) -> Void = { _ in }
    var onClose: (Tab) -> Void = { _ in }
    var onNew: (Bool) -> Void = { _ in }
    var onDone: () -> Void = {}
    var onSide: () -> Void = {}
    private(set) var secret = false
    let plus = UIButton(type: .system), done = UIButton(type: .system), regular = UIButton(type: .custom), secretly = UIButton(type: .custom)
    private let heading = UILabel(), hint = UILabel(), choice = UIStackView(), head = UIStackView()
    private var low: [NSLayoutConstraint] = [], up: [NSLayoutConstraint] = []
    var top = false { didSet { NSLayoutConstraint.deactivate(top ? low : up); NSLayoutConstraint.activate(top ? up : low) } }
    private var wide: NSLayoutConstraint!
    private(set) var list: UICollectionView!
    private var rows: UICollectionViewDiffableDataSource<Int, ObjectIdentifier>!

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = Look.frame
        accessibilityViewIsModal = true
        heading.font = Look.font(24, .semibold, .title2)
        heading.adjustsFontForContentSizeCategory = true
        heading.textColor = Look.ink
        heading.accessibilityTraits = .header

        let layout = UICollectionViewCompositionalLayout { _, room in
            let width = room.container.effectiveContentSize.width - 32
            let least = UIFontMetrics(forTextStyle: .footnote).scaledValue(for: 136, compatibleWith: room.traitCollection)
            let n = max(1, min(width > 500 ? 4 : 2, Int((width + 16) / (least + 16))))
            let item = NSCollectionLayoutItem(layoutSize: .init(widthDimension: .fractionalWidth(1 / CGFloat(n)), heightDimension: .fractionalHeight(1)))
            let row = NSCollectionLayoutGroup.horizontal(layoutSize: .init(widthDimension: .fractionalWidth(1), heightDimension: .absolute(240)),
                                                         repeatingSubitem: item, count: n)
            row.interItemSpacing = .fixed(16)
            let part = NSCollectionLayoutSection(group: row)
            part.interGroupSpacing = 16
            part.contentInsets = .init(top: 8, leading: 16, bottom: 16, trailing: 16)
            return part
        }
        list = UICollectionView(frame: .zero, collectionViewLayout: layout)
        list.backgroundColor = .clear
        list.contentInsetAdjustmentBehavior = .never
        list.alwaysBounceVertical = true
        list.delegate = self
        let cell = UICollectionView.CellRegistration<Picture, ObjectIdentifier> { [weak self] cell, _, id in
            guard let self, let tab = self.tabs().first(where: { ObjectIdentifier($0) == id }) else { return }
            cell.show(tab, front: tab === self.front()) { [weak self] in self?.onClose(tab) }
        }
        rows = UICollectionViewDiffableDataSource(collectionView: list) { $0.dequeueConfiguredReusableCell(using: cell, for: $1, item: $2) }

        plus.setImage(Look.plus, for: .normal)
        plus.tintColor = Look.ink
        plus.addAction(UIAction { [weak self] _ in self.map { $0.onNew($0.secret) } }, for: .touchUpInside)
        done.setTitleColor(Look.ink, for: .normal)
        done.titleLabel?.font = Look.font(17, .semibold)
        done.titleLabel?.adjustsFontForContentSizeCategory = true
        done.titleLabel?.maximumContentSizeCategory = .extraExtraExtraLarge
        done.contentHorizontalAlignment = .trailing
        done.addAction(UIAction { [weak self] _ in self?.onDone() }, for: .touchUpInside)

        choice.backgroundColor = Look.wash
        choice.layer.cornerRadius = Look.corner
        for (button, side) in [(regular, false), (secretly, true)] {
            button.setTitleColor(Look.ink, for: .normal)
            button.titleLabel?.adjustsFontForContentSizeCategory = true
            button.titleLabel?.maximumContentSizeCategory = .extraExtraExtraLarge
            button.titleLabel?.adjustsFontSizeToFitWidth = true
            button.titleLabel?.minimumScaleFactor = 0.7
            button.layer.cornerRadius = Look.corner
            button.addAction(UIAction { [weak self] _ in self?.side(side) }, for: .touchUpInside)
            choice.addArrangedSubview(button)
        }
        choice.distribution = .fillEqually
        hint.font = .preferredFont(forTextStyle: .subheadline)
        hint.adjustsFontForContentSizeCategory = true
        hint.textColor = Look.quiet
        hint.numberOfLines = 0

        head.axis = .vertical
        head.spacing = 4
        head.addArrangedSubview(heading)
        head.addArrangedSubview(hint)
        for part in [head, list!, plus, choice, done] { part.translatesAutoresizingMaskIntoConstraints = false; addSubview(part) }
        let safe = safeAreaLayoutGuide
        let middle = choice.centerXAnchor.constraint(equalTo: safe.centerXAnchor)
        middle.priority = .defaultHigh
        wide = choice.widthAnchor.constraint(equalToConstant: 176)
        wide.priority = .defaultHigh
        done.setContentCompressionResistancePriority(.required, for: .horizontal)
        low = [head.topAnchor.constraint(equalTo: safe.topAnchor, constant: 16), list.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -Look.bar),
               plus.centerYAnchor.constraint(equalTo: safe.bottomAnchor, constant: -Look.bar / 2)]
        up = [head.topAnchor.constraint(equalTo: safe.topAnchor, constant: Look.bar + 8), list.bottomAnchor.constraint(equalTo: bottomAnchor),
              plus.centerYAnchor.constraint(equalTo: safe.topAnchor, constant: Look.bar / 2)]
        NSLayoutConstraint.activate(low + [
            head.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 16),
            head.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
            list.topAnchor.constraint(equalTo: head.bottomAnchor, constant: 8),
            list.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            list.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            plus.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: Look.side),
            plus.widthAnchor.constraint(equalToConstant: Look.touch),
            plus.heightAnchor.constraint(equalToConstant: Look.touch),
            middle, wide,
            choice.centerYAnchor.constraint(equalTo: plus.centerYAnchor),
            choice.heightAnchor.constraint(equalToConstant: Look.touch),
            choice.leadingAnchor.constraint(greaterThanOrEqualTo: plus.trailingAnchor, constant: 8),
            choice.trailingAnchor.constraint(lessThanOrEqualTo: done.leadingAnchor, constant: -8),
            done.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -Look.corner),
            done.centerYAnchor.constraint(equalTo: plus.centerYAnchor),
            done.widthAnchor.constraint(greaterThanOrEqualToConstant: 64),
            done.heightAnchor.constraint(equalToConstant: Look.touch),
        ])
        words()
    }
    required init?(coder: NSCoder) { fatalError() }

    func words() {
        done.setTitle(Core.word("Done"), for: .normal)
        regular.setTitle(Core.word("Tabs"), for: .normal)
        secretly.setTitle(Core.word("Private"), for: .normal)
        secretly.accessibilityLabel = Core.word("Private tabs")
        hint.text = Core.fill("Private tabs are never saved. They close when you close {app}.", [:])
        tell()
        measure()
    }

    private func tell() {
        heading.text = secret ? Core.word("Private tabs") : Core.word("Tabs")
        hint.isHidden = !secret
        plus.accessibilityLabel = Core.word("New tab") + (secret ? ", " + Core.word("private tab") : "")
    }

    /// Wide enough for either word when it is the bold one, so that nothing moves when the other is pressed.
    private func measure() {
        let size = min(traitCollection.preferredContentSizeCategory, .extraExtraExtraLarge)
        let font = UIFontMetrics(forTextStyle: .subheadline).scaledFont(for: .systemFont(ofSize: 15, weight: .semibold), compatibleWith: UITraitCollection(preferredContentSizeCategory: size))
        let words = [regular, secretly].map { (($0.title(for: .normal) ?? "") as NSString).size(withAttributes: [.font: font]).width }
        wide.constant = 2 * max(88, ceil(words.max()! + 16))
    }

    override func traitCollectionDidChange(_ before: UITraitCollection?) {
        super.traitCollectionDidChange(before)
        measure()
    }

    func side(_ secret: Bool) {
        measure()
        self.secret = secret
        for (button, on) in [(regular, !secret), (secretly, secret)] {
            button.backgroundColor = on ? Look.ground : .clear
            button.titleLabel?.font = Look.font(15, on ? .semibold : .regular, .subheadline)
            button.accessibilityTraits = on ? [.button, .selected] : .button
        }
        tell()
        onSide()
        fill(moving: false)
    }

    func fill(moving: Bool) {
        var now = NSDiffableDataSourceSnapshot<Int, ObjectIdentifier>()
        now.appendSections([0])
        let mine = tabs().filter { $0.secret == secret }.map { ObjectIdentifier($0) }
        now.appendItems(mine)
        let old = Set(rows.snapshot().itemIdentifiers)
        now.reconfigureItems(mine.filter(old.contains))
        rows.apply(now, animatingDifferences: moving && !UIAccessibility.isReduceMotionEnabled)
    }

    func reveal(_ tab: Tab) {
        layoutIfNeeded()
        if let at = rows.indexPath(for: ObjectIdentifier(tab)) { list.scrollToItem(at: at, at: .centeredVertically, animated: false) }
    }

    func collectionView(_ view: UICollectionView, didSelectItemAt at: IndexPath) {
        view.deselectItem(at: at, animated: false)
        if let id = rows.itemIdentifier(for: at), let tab = tabs().first(where: { ObjectIdentifier($0) == id }) { onOpen(tab) }
    }

    /// One tab: its letter, title and ×, over the top of its page.
    private final class Picture: UICollectionViewCell, UIGestureRecognizerDelegate {
        private let card = Card(line: Look.line), badge = Badge(grows: false), name = UILabel(), shut = UIButton(type: .system)
        private let body = UIView(), image = UIImageView(), words = UILabel()
        private var onClose: () -> Void = {}
        private weak var tab: Tab?

        override init(frame: CGRect) {
            super.init(frame: frame)
            card.backgroundColor = Look.card
            card.layer.cornerRadius = Look.corner
            card.clipsToBounds = true
            body.backgroundColor = Look.ground
            body.clipsToBounds = true
            name.adjustsFontForContentSizeCategory = true
            name.maximumContentSizeCategory = .extraExtraExtraLarge   // the line it stands in is 40 high
            name.textColor = Look.ink
            words.font = Look.font(15, .semibold, .subheadline)
            words.adjustsFontForContentSizeCategory = true
            words.textColor = Look.quiet
            words.numberOfLines = 0
            shut.setImage(Look.close, for: .normal)
            shut.tintColor = Look.quiet
            shut.addAction(UIAction { [weak self] _ in self?.onClose() }, for: .touchUpInside)
            body.addSubview(image)
            contentView.addSubview(card)
            for part in [body, badge, name, shut] { card.addSubview(part) }
            body.addSubview(words)
            for part in [card, body, name, shut, words] { part.translatesAutoresizingMaskIntoConstraints = false }
            NSLayoutConstraint.activate([
                card.topAnchor.constraint(equalTo: contentView.topAnchor),
                card.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
                card.leadingAnchor.constraint(equalTo: contentView.leadingAnchor),
                card.trailingAnchor.constraint(equalTo: contentView.trailingAnchor),
                badge.leadingAnchor.constraint(equalTo: card.leadingAnchor, constant: 8),
                badge.centerYAnchor.constraint(equalTo: card.topAnchor, constant: 20),
                name.leadingAnchor.constraint(equalTo: badge.trailingAnchor, constant: 8),
                name.centerYAnchor.constraint(equalTo: badge.centerYAnchor),
                name.trailingAnchor.constraint(equalTo: shut.leadingAnchor, constant: 8),
                shut.topAnchor.constraint(equalTo: card.topAnchor),
                shut.trailingAnchor.constraint(equalTo: card.trailingAnchor),
                shut.widthAnchor.constraint(equalToConstant: Look.touch),
                shut.heightAnchor.constraint(equalToConstant: Look.touch),
                body.topAnchor.constraint(equalTo: card.topAnchor, constant: 40),
                body.leadingAnchor.constraint(equalTo: card.leadingAnchor),
                body.trailingAnchor.constraint(equalTo: card.trailingAnchor),
                body.bottomAnchor.constraint(equalTo: card.bottomAnchor),
                words.topAnchor.constraint(equalTo: body.topAnchor, constant: 16),
                words.leadingAnchor.constraint(equalTo: body.leadingAnchor, constant: 16),
                words.trailingAnchor.constraint(equalTo: body.trailingAnchor, constant: -16),
                words.bottomAnchor.constraint(lessThanOrEqualTo: body.bottomAnchor, constant: -16),
            ])
            shut.imageEdgeInsets = UIEdgeInsets(top: -4, left: 0, bottom: 0, right: 0)   // level with the title, whose line is 40
            card.bringSubviewToFront(shut)
            let swipe = UIPanGestureRecognizer(target: self, action: #selector(swiped))
            swipe.delegate = self
            contentView.addGestureRecognizer(swipe)
            isAccessibilityElement = true
        }
        required init?(coder: NSCoder) { fatalError() }

        func show(_ tab: Tab, front: Bool, _ close: @escaping () -> Void) {
            onClose = close
            card.transform = .identity
            card.alpha = 1
            card.colour = front ? Look.ink : Look.line
            card.line = front ? 2 : nil
            name.text = tab.name
            name.font = Look.font(13, front ? .semibold : .regular, .footnote)
            badge.show(tab.url?.absoluteString ?? "", tab.name)
            self.tab = tab
            image.image = tab.blank ? nil : tab.picture
            words.text = image.image == nil ? tab.name : nil
            if image.image == nil, !tab.blank {
                tab.fetch { [weak self, weak tab] found in
                    guard let self, let found, let tab, self.tab === tab else { return }
                    self.image.image = found
                    self.words.text = nil
                    self.setNeedsLayout()
                }
            }
            accessibilityLabel = tab.name
            accessibilityTraits = front ? [.button, .selected] : .button
            accessibilityCustomActions = [UIAccessibilityCustomAction(name: Core.word("Close")) { _ in close(); return true }]
            setNeedsLayout()
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            guard let size = image.image?.size, size.width > 0 else { return }
            card.layoutIfNeeded()
            image.frame = CGRect(x: 0, y: 0, width: body.bounds.width, height: body.bounds.width * size.height / size.width)
        }

        override func gestureRecognizerShouldBegin(_ one: UIGestureRecognizer) -> Bool {
            guard let pan = one as? UIPanGestureRecognizer else { return super.gestureRecognizerShouldBegin(one) }
            let v = pan.velocity(in: self)
            return abs(v.x) > abs(v.y) * 1.5
        }

        @objc private func swiped(_ pan: UIPanGestureRecognizer) {
            let x = pan.translation(in: self).x
            switch pan.state {
            case .changed:
                card.transform = CGAffineTransform(translationX: x, y: 0)
                card.alpha = max(0.3, 1 - abs(x) / bounds.width)
            case .ended where abs(x) > bounds.width * 0.4 || abs(pan.velocity(in: self).x) > 800 && abs(x) > 24:
                onClose()
            case .ended, .cancelled, .failed:
                UIView.animate(withDuration: 0.2) { self.card.transform = .identity; self.card.alpha = 1 }
            default: break
            }
        }
    }
}

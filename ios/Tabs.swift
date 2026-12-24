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
    var asked: WKNavigation?           // the page the person asked for, not one a page sent them to
    var starting: WKNavigation?        // a page on its way; until it is here the tab is still the one before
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
    var group: UInt64 = 0              // 0: in none

    init(secret: Bool = false, kept: [String: Any] = [:]) {
        self.secret = secret
        self.kept = kept
        url = (kept["url"] as? String).flatMap { $0.isEmpty ? nil : URL(string: $0) }
        title = kept["title"] as? String ?? ""
        group = (kept["group"] as? NSNumber)?.uint64Value ?? 0
    }

    var blank: Bool { url == nil && view == nil }

    var name: String {
        if blank { return Core.word("New tab") }
        return title.isEmpty ? Core.ask("host", ["url": url?.absoluteString ?? ""])["text"] as? String ?? "" : title
    }

    var saved: [String: Any] {
        kept.merging(["url": url?.absoluteString ?? "", "title": title, "private": secret, "group": group]) { $1 }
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

/// Tabs kept together under a name and a colour, as the desktop keeps them. A private group is never saved.
@MainActor
final class TabGroup {
    let id: UInt64, secret: Bool
    var name: String, colour: Int, folded: Bool

    init(id: UInt64, secret: Bool, name: String, colour: Int, folded: Bool = false) {
        (self.id, self.secret, self.name, self.colour, self.folded) = (id, secret, name, colour, folded)
    }

    convenience init?(kept: [String: Any]) {
        guard let id = (kept["id"] as? NSNumber)?.uint64Value, id != 0 else { return nil }
        self.init(id: id, secret: false, name: kept["name"] as? String ?? "", colour: min(max(0, kept["colour"] as? Int ?? 0), Self.colours.count - 1),
                  folded: kept["collapsed"] as? Bool ?? false)
    }

    var saved: [String: Any] { ["id": id, "name": name, "colour": colour, "collapsed": folded, "private": secret] }

    /// The desktop's colours (src/browser.rs, GROUP_COLOURS); the first is none.
    static let colours: [(UInt32, String)] = [(0x737885, "None"), (0x4285f5, "Blue"), (0x33a873, "Green"), (0xf59e33, "Orange"), (0xe65466, "Red"), (0x9e66e6, "Violet")]
    static func tint(_ n: Int) -> UIColor {
        let c = colours[min(max(0, n), colours.count - 1)].0
        return UIColor(red: CGFloat(c >> 16) / 255, green: CGFloat(c >> 8 & 255) / 255, blue: CGFloat(c & 255) / 255, alpha: 1)
    }
    var tint: UIColor { Self.tint(colour) }
}

/// What is asked of the tabs' groups, from a card's menu or a group's heading.
enum GroupAct {
    case new(Tab, ask: Bool), join(Tab, TabGroup), leave(Tab)
    case rename(TabGroup, String?), paint(TabGroup, Int), fold(TabGroup), ungroup(TabGroup), close(TabGroup), open(TabGroup)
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
    var groups: () -> [TabGroup] = { [] }
    var act: (GroupAct) -> Void = { _ in }
    private(set) var secret = false
    let plus = UIButton(type: .system), done = UIButton(type: .system), regular = UIButton(type: .custom), secretly = UIButton(type: .custom)
    /// With no private tab: a way in that is not only the + in the corner.
    let fresh = UIButton(type: .system)
    /// Your background, when it is asked to be behind the grid too.
    let backdrop = Backdrop()
    private let heading = UILabel(), hint = UILabel(), choice = UIStackView(), head = UIStackView()
    private var heads: [String: TabGroup] = [:]
    private let freshRow = UIStackView()
    private var low: [NSLayoutConstraint] = [], up: [NSLayoutConstraint] = []
    var top = false { didSet { NSLayoutConstraint.deactivate(top ? low : up); NSLayoutConstraint.activate(top ? up : low) } }
    private var wide: NSLayoutConstraint!
    private(set) var list: UICollectionView!
    private var rows: UICollectionViewDiffableDataSource<String, ObjectIdentifier>!

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = Look.frame
        backdrop.frame = bounds
        backdrop.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        backdrop.isHidden = true
        addSubview(backdrop)
        accessibilityViewIsModal = true
        heading.font = Look.font(24, .semibold, .title2)
        heading.adjustsFontForContentSizeCategory = true
        heading.textColor = Look.ink
        heading.accessibilityTraits = .header

        let layout = UICollectionViewCompositionalLayout { [weak self] at, room in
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
            // A group's tabs under its name and colour.
            if let self, let id = self.rows?.snapshot().sectionIdentifiers[safe: at], self.heads[id] != nil {
                let head = NSCollectionLayoutBoundarySupplementaryItem(layoutSize: .init(widthDimension: .fractionalWidth(1), heightDimension: .estimated(Look.touch)),
                                                                       elementKind: UICollectionView.elementKindSectionHeader, alignment: .top)
                part.boundarySupplementaryItems = [head]
                part.contentInsets.top = 4
            }
            return part
        }
        list = UICollectionView(frame: .zero, collectionViewLayout: layout)
        list.backgroundColor = .clear
        list.contentInsetAdjustmentBehavior = .never
        list.alwaysBounceVertical = true
        list.delegate = self
        let cell = UICollectionView.CellRegistration<Picture, ObjectIdentifier> { [weak self] cell, _, id in
            guard let self, let tab = self.tabs().first(where: { ObjectIdentifier($0) == id }) else { return }
            let group = self.groups().first { $0.id == tab.group && $0.secret == tab.secret }
            cell.show(tab, front: tab === self.front(), tint: group.map { $0.colour == 0 ? Look.quiet : $0.tint }) { [weak self] in self?.onClose(tab) }
        }
        rows = UICollectionViewDiffableDataSource(collectionView: list) { $0.dequeueConfiguredReusableCell(using: cell, for: $1, item: $2) }
        let named = UICollectionView.SupplementaryRegistration<Head>(elementKind: UICollectionView.elementKindSectionHeader) { [weak self] head, _, at in
            guard let self, let id = self.rows.snapshot().sectionIdentifiers[safe: at.section], let group = self.heads[id] else { return }
            head.show(group, self.tabs().filter { $0.group == group.id && $0.secret == group.secret }.count, menu: self.menu(group), act: self.act)
        }
        rows.supplementaryViewProvider = { $0.dequeueConfiguredReusableSupplementary(using: named, for: $2) }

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
        hint.font = Look.font(.subheadline)
        hint.adjustsFontForContentSizeCategory = true
        hint.textColor = Look.quiet
        hint.numberOfLines = 0

        head.axis = .vertical
        head.spacing = 4
        var look = UIButton.Configuration.filled()
        look.baseBackgroundColor = Look.wash
        look.baseForegroundColor = Look.ink
        look.image = Look.plus
        look.imagePadding = 8
        look.cornerStyle = .capsule
        look.contentInsets = .init(top: 10, leading: 16, bottom: 10, trailing: 20)
        look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { was in
            var now = was
            now.font = Look.font(.headline)
            return now
        }
        fresh.configuration = look
        fresh.addAction(UIAction { [weak self] _ in self?.onNew(true) }, for: .touchUpInside)
        for part in [fresh, UIView()] { freshRow.addArrangedSubview(part) }
        fresh.setContentHuggingPriority(.required, for: .horizontal)
        head.addArrangedSubview(heading)
        head.addArrangedSubview(hint)
        head.addArrangedSubview(freshRow)
        head.setCustomSpacing(16, after: hint)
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
        fresh.configuration?.title = Core.word("New private tab")
        tell()
        measure()
    }

    private func tell() {
        heading.text = secret ? Core.word("Private tabs") : Core.word("Tabs")
        hint.isHidden = !secret
        freshRow.isHidden = !secret || tabs().contains(where: \.secret)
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

    /// The tabs in their order; a group's together, under its heading, where its first tab is.
    func fill(moving: Bool) {
        var now = NSDiffableDataSourceSnapshot<String, ObjectIdentifier>()
        let mine = tabs().filter { $0.secret == secret }
        let known = Dictionary(groups().filter { $0.secret == secret }.map { ($0.id, $0) }) { a, _ in a }
        heads = [:]
        var loose = 0, placed = Set<UInt64>()
        for (i, tab) in mine.enumerated() {
            if let group = known[tab.group] {
                guard placed.insert(group.id).inserted else { continue }
                let id = "g\(group.id)"
                heads[id] = group
                now.appendSections([id])
                if !group.folded { now.appendItems(mine.filter { $0.group == group.id }.map { ObjectIdentifier($0) }, toSection: id) }
            } else {
                if i == 0 || known[mine[i - 1].group] != nil { loose += 1; now.appendSections(["t\(loose)"]) }
                now.appendItems([ObjectIdentifier(tab)], toSection: "t\(loose)")
            }
        }
        let old = Set(rows.snapshot().itemIdentifiers)
        now.reconfigureItems(now.itemIdentifiers.filter(old.contains))
        now.reloadSections(now.sectionIdentifiers.filter { heads[$0] != nil && rows.snapshot().sectionIdentifiers.contains($0) })
        rows.apply(now, animatingDifferences: moving && !UIAccessibility.isReduceMotionEnabled)
        freshRow.isHidden = !secret || !mine.isEmpty
    }

    /// For the tests: each section, a group's by its name, the others "-", with how many pictures it shows.
    var shape: String {
        let now = rows.snapshot()
        return now.sectionIdentifiers.map { "\(heads[$0]?.name ?? "-") \(now.numberOfItems(inSection: $0))" }.joined(separator: "|")
    }

    /// The background, when it is behind the grid too; private's is noir while private tabs are always dark.
    func dress(_ prefs: [String: Any], night: Bool) {
        let behind = prefs["wall_behind"] as? Bool ?? false
        backdrop.isHidden = !behind
        backgroundColor = behind ? Look.ground : Look.frame
        if behind { backdrop.dress(prefs, night: night, noir: secret && prefs["private_look"] as? String != "own") }
    }

    /// Whether the words over it are to be light.
    var dark: Bool { !backdrop.isHidden && backdrop.dark }

    /// A group's menu: the desktop's words, and its colours.
    private func menu(_ group: TabGroup) -> UIMenu {
        let colours = TabGroup.colours.indices.map { n in
            UIAction(title: Core.word(TabGroup.colours[n].1), image: n == 0 ? nil : Self.dot(TabGroup.tint(n)), state: n == group.colour ? .on : .off) { [weak self] _ in
                self?.act(.paint(group, n))
            }
        }
        return UIMenu(children: [
            UIAction(title: Core.word("New Tab in Group"), image: Look.plus) { [weak self] _ in self?.act(.open(group)) },
            UIAction(title: Core.word("Rename Group")) { [weak self] _ in self?.act(.rename(group, nil)) },
            UIMenu(title: Core.word("Colour"), children: colours),
            UIAction(title: Core.word(group.folded ? "Expand Group" : "Collapse Group")) { [weak self] _ in self?.act(.fold(group)) },
            UIAction(title: Core.word("Ungroup Tabs")) { [weak self] _ in self?.act(.ungroup(group)) },
            UIAction(title: Core.word("Close Group"), attributes: .destructive) { [weak self] _ in self?.act(.close(group)) },
        ])
    }

    static func dot(_ colour: UIColor) -> UIImage {
        UIGraphicsImageRenderer(size: CGSize(width: 16, height: 16)).image { _ in colour.setFill(); UIBezierPath(ovalIn: CGRect(x: 2, y: 2, width: 12, height: 12)).fill() }
            .withRenderingMode(.alwaysOriginal)
    }

    /// A tab's own menu: into a group, out of one, or closed.
    func collectionView(_ view: UICollectionView, contextMenuConfigurationForItemsAt at: [IndexPath], point: CGPoint) -> UIContextMenuConfiguration? {
        guard let first = at.first, let id = rows.itemIdentifier(for: first), let tab = tabs().first(where: { ObjectIdentifier($0) == id }) else { return nil }
        return UIContextMenuConfiguration(identifier: nil, previewProvider: nil) { [weak self] _ in
            guard let self else { return nil }
            let others = self.groups().filter { $0.secret == tab.secret && $0.id != tab.group }
            var all: [UIMenuElement] = [UIAction(title: Core.word("Add to New Group"), image: Look.plus) { [weak self] _ in self?.act(.new(tab, ask: true)) }]
            if !others.isEmpty {
                all.append(UIMenu(title: Core.word("Add to Group"), children: others.map { group in
                    UIAction(title: group.name, image: Self.dot(group.tint)) { [weak self] _ in self?.act(.join(tab, group)) }
                }))
            }
            if tab.group != 0 { all.append(UIAction(title: Core.word("Remove from Group")) { [weak self] _ in self?.act(.leave(tab)) }) }
            all.append(UIAction(title: Core.word("Close"), image: Look.close, attributes: .destructive) { [weak self] _ in self?.onClose(tab) })
            return UIMenu(children: all)
        }
    }

    /// A group's heading: its colour, name and how many tabs; pressed, it folds. Its menu is beside it.
    private final class Head: UICollectionReusableView {
        private let fold = UIControl(), dot = UIView(), name = UILabel(), count = UILabel(), arrow = UIImageView(), more = UIButton(type: .system)
        private var group: TabGroup?
        private var act: (GroupAct) -> Void = { _ in }

        override init(frame: CGRect) {
            super.init(frame: frame)
            dot.layer.cornerRadius = 6
            name.font = Look.font(.headline)
            name.adjustsFontForContentSizeCategory = true
            name.textColor = Look.ink
            name.numberOfLines = 0
            count.font = Look.font(.subheadline)
            count.adjustsFontForContentSizeCategory = true
            count.textColor = Look.quiet
            arrow.tintColor = Look.quiet
            arrow.contentMode = .center
            more.setImage(Look.grow(Look.menu), for: .normal)
            more.tintColor = Look.ink
            more.showsMenuAsPrimaryAction = true
            let line = UIStackView(arrangedSubviews: [dot, name, count, arrow])
            line.spacing = 8
            line.alignment = .center
            line.isUserInteractionEnabled = false
            name.setContentHuggingPriority(.defaultLow, for: .horizontal)
            count.setContentHuggingPriority(.required, for: .horizontal)
            arrow.setContentHuggingPriority(.required, for: .horizontal)
            for part in [line, fold, more, dot] as [UIView] { part.translatesAutoresizingMaskIntoConstraints = false }
            fold.addSubview(line)
            addSubview(fold)
            addSubview(more)
            NSLayoutConstraint.activate([
                dot.widthAnchor.constraint(equalToConstant: 12), dot.heightAnchor.constraint(equalToConstant: 12),
                fold.leadingAnchor.constraint(equalTo: leadingAnchor), fold.topAnchor.constraint(equalTo: topAnchor), fold.bottomAnchor.constraint(equalTo: bottomAnchor),
                fold.trailingAnchor.constraint(equalTo: more.leadingAnchor),
                fold.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch),
                line.leadingAnchor.constraint(equalTo: fold.leadingAnchor), line.trailingAnchor.constraint(lessThanOrEqualTo: fold.trailingAnchor),
                line.topAnchor.constraint(equalTo: fold.topAnchor, constant: 8), line.bottomAnchor.constraint(equalTo: fold.bottomAnchor, constant: -8),
                more.trailingAnchor.constraint(equalTo: trailingAnchor, constant: 4), more.centerYAnchor.constraint(equalTo: centerYAnchor),
                more.widthAnchor.constraint(equalToConstant: Look.touch), more.heightAnchor.constraint(equalToConstant: Look.touch),
            ])
            fold.addAction(UIAction { [weak self] _ in if let group = self?.group { self?.act(.fold(group)) } }, for: .touchUpInside)
            fold.isAccessibilityElement = true
            fold.accessibilityTraits = .button
        }
        required init?(coder: NSCoder) { fatalError() }

        func show(_ group: TabGroup, _ n: Int, menu: UIMenu, act: @escaping (GroupAct) -> Void) {
            self.group = group
            self.act = act
            dot.backgroundColor = group.colour == 0 ? Look.quiet : group.tint
            name.text = group.name
            count.text = "\(n)"
            arrow.image = Look.grow(group.folded ? Look.chevron : Look.down)
            more.menu = menu
            more.accessibilityLabel = Core.word("Menu") + ", " + group.name
            fold.accessibilityLabel = "\(group.name), \(n)"
            fold.accessibilityHint = Core.word(group.folded ? "Expand Group" : "Collapse Group")
            fold.accessibilityTraits = [.button, .header]
        }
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
        private let body = UIView(), image = UIImageView(), words = UILabel(), band = UIView()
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
            for part in [band, body, badge, name, shut] { card.addSubview(part) }
            band.translatesAutoresizingMaskIntoConstraints = false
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
                band.topAnchor.constraint(equalTo: card.topAnchor), band.leadingAnchor.constraint(equalTo: card.leadingAnchor),
                band.trailingAnchor.constraint(equalTo: card.trailingAnchor), band.heightAnchor.constraint(equalToConstant: 40),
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

        /// `tint`: its group's colour, along the top of the card.
        func show(_ tab: Tab, front: Bool, tint: UIColor?, _ close: @escaping () -> Void) {
            onClose = close
            band.backgroundColor = tint?.withAlphaComponent(0.28)
            band.isHidden = tint == nil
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

extension Array {
    subscript(safe at: Int) -> Element? { indices.contains(at) ? self[at] : nil }
}

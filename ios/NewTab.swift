import UIKit

/// The new tab: a background, and the sites of the bookmarks' Home folder within the thumb's reach.
/// The bar lies over it, as clear as the background lets it be.
final class NewTab: UIView, UICollectionViewDelegate {
    var onOpen: (String) -> Void = { _ in }
    var onAdd: () -> Void = {}
    /// Said at the top: at night a private one looks like any other.
    var secret = false { didSet { heading.isHidden = !secret; hint.isHidden = !secret } }
    private let heading = UILabel(), hint = UILabel()
    let backdrop = Backdrop()
    /// Whether light words are read on it.
    var dark: Bool { backdrop.dark }
    var picture: UIImage? { backdrop.picture }
    var wearing: String { backdrop.wearing }
    private var low: [NSLayoutConstraint] = [], up: [NSLayoutConstraint] = []
    var top = false { didSet { NSLayoutConstraint.deactivate(top ? low : up); NSLayoutConstraint.activate(top ? up : low) } }
    private var sites: [(url: String, title: String)] = []
    private var rows: UICollectionViewDiffableDataSource<Int, String>!
    private(set) var list: UICollectionView!
    private static let add = "+"

    override init(frame: CGRect) {
        super.init(frame: frame)
        backdrop.frame = bounds
        backdrop.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        addSubview(backdrop)
        hint.font = Look.font(.subheadline)
        hint.adjustsFontForContentSizeCategory = true
        hint.textColor = Look.quiet
        hint.numberOfLines = 0
        hint.isHidden = true
        hint.translatesAutoresizingMaskIntoConstraints = false
        heading.font = Look.font(24, .semibold, .title2)
        heading.adjustsFontForContentSizeCategory = true
        heading.textColor = Look.ink
        heading.accessibilityTraits = .header
        heading.isHidden = true
        heading.translatesAutoresizingMaskIntoConstraints = false
        let layout = UICollectionViewCompositionalLayout { _, room in
            // As many as fit at the reader's text size: four, as drawn, down to one.
            let tile = UIFontMetrics(forTextStyle: .footnote).scaledValue(for: 72, compatibleWith: room.traitCollection)
            let width = room.container.effectiveContentSize.width - 32
            let n = max(1, min(width > 500 ? 8 : 4, Int((width + 8) / (tile + 8))))
            let gap = n == 1 ? 0 : (width - CGFloat(n) * tile) / CGFloat(n - 1)
            let item = NSCollectionLayoutItem(layoutSize: .init(widthDimension: .absolute(min(tile, width)), heightDimension: .estimated(80)))
            let row = NSCollectionLayoutGroup.horizontal(layoutSize: .init(widthDimension: .fractionalWidth(1), heightDimension: .estimated(80)),
                                                         repeatingSubitem: item, count: n)
            row.interItemSpacing = .fixed(floor(gap))
            let part = NSCollectionLayoutSection(group: row)
            part.interGroupSpacing = 24
            part.contentInsets = .init(top: 16, leading: 16, bottom: 32, trailing: 16)
            return part
        }
        list = Low(frame: .zero, collectionViewLayout: layout)
        list.backgroundColor = .clear
        list.contentInsetAdjustmentBehavior = .never
        list.delegate = self
        list.translatesAutoresizingMaskIntoConstraints = false
        addSubview(list)
        addSubview(heading)
        addSubview(hint)
        low = [heading.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: 16), list.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor),
               list.bottomAnchor.constraint(equalTo: safeAreaLayoutGuide.bottomAnchor, constant: -Look.bar)]
        up = [heading.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: Look.bar + 16), list.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: Look.bar),
              list.bottomAnchor.constraint(equalTo: safeAreaLayoutGuide.bottomAnchor)]
        NSLayoutConstraint.activate(low + [
            hint.topAnchor.constraint(equalTo: heading.bottomAnchor, constant: 4),
            hint.leadingAnchor.constraint(equalTo: heading.leadingAnchor), hint.trailingAnchor.constraint(equalTo: heading.trailingAnchor),
            heading.leadingAnchor.constraint(equalTo: safeAreaLayoutGuide.leadingAnchor, constant: 16),
            heading.trailingAnchor.constraint(equalTo: safeAreaLayoutGuide.trailingAnchor, constant: -16),
            list.leadingAnchor.constraint(equalTo: safeAreaLayoutGuide.leadingAnchor),
            list.trailingAnchor.constraint(equalTo: safeAreaLayoutGuide.trailingAnchor),
        ])
        let cell = UICollectionView.CellRegistration<Tile, String> { [weak self] cell, _, url in
            cell.show(self?.sites.first { $0.url == url })
        }
        rows = UICollectionViewDiffableDataSource(collectionView: list) { $0.dequeueConfiguredReusableCell(using: cell, for: $1, item: $2) }
        words()
    }
    required init?(coder: NSCoder) { fatalError() }

    func words() {
        heading.text = Core.word("Private tabs")
        hint.text = Core.fill("Private tabs are never saved. They close when you close {app}.", [:])
        fill()
    }

    /// The background chosen. A private tab has noir unless private tabs are to look like the others.
    func dress(_ prefs: [String: Any], night: Bool) {
        backdrop.dress(prefs, night: night, noir: secret && prefs["private_look"] as? String != "own")
    }

    var names: String { sites.map(\.title).joined(separator: ",") }

    func fill() {
        sites = (Core.ask("tiles")["tiles"] as? [[String: Any]] ?? []).map { ($0["url"] as? String ?? "", $0["title"] as? String ?? "") }
        var now = NSDiffableDataSourceSnapshot<Int, String>()
        now.appendSections([0])
        var seen = Set<String>()
        now.appendItems(sites.map(\.url).filter { seen.insert($0).inserted } + (sites.count < 12 ? [Self.add] : []))
        let old = Set(rows.snapshot().itemIdentifiers)
        now.reconfigureItems(now.itemIdentifiers.filter(old.contains))   // a picture or a word may be new
        rows.apply(now, animatingDifferences: false)
    }

    func collectionView(_ view: UICollectionView, didSelectItemAt at: IndexPath) {
        view.deselectItem(at: at, animated: false)
        guard let url = rows.itemIdentifier(for: at) else { return }
        url == Self.add ? onAdd() : onOpen(url)
    }

    func collectionView(_ view: UICollectionView, contextMenuConfigurationForItemAt at: IndexPath, point: CGPoint) -> UIContextMenuConfiguration? {
        guard let url = rows.itemIdentifier(for: at), url != Self.add else { return nil }
        return UIContextMenuConfiguration(identifier: nil, previewProvider: nil) { _ in
            UIMenu(children: [UIAction(title: Core.word("Remove from Home"), attributes: .destructive) { [weak self] _ in
                _ = Core.ask("remove tile", ["url": url])
                self?.fill()
            }])
        }
    }

    /// Few tiles lie at the bottom, near the thumb; many fill it and scroll.
    private final class Low: UICollectionView {
        override func layoutSubviews() {
            super.layoutSubviews()
            let top = max(0, bounds.height - collectionViewLayout.collectionViewContentSize.height)
            if abs(contentInset.top - top) > 0.5 {
                contentInset.top = top
                contentOffset.y = -top
            }
        }
    }

    private final class Tile: UICollectionViewCell {
        private let box = Card(line: UIColor { $0.userInterfaceStyle == .dark ? UIColor(white: 1, alpha: 0.1) : .clear }), badge = Badge(grows: false), name = UILabel(), plus = UIImageView(image: Look.plus)

        override init(frame: CGRect) {
            super.init(frame: frame)
            box.backgroundColor = Look.grey(0xff, 0x2d)
            box.layer.cornerRadius = Look.corner
            name.font = Look.font(13, .regular, .footnote)
            name.adjustsFontForContentSizeCategory = true
            name.textColor = Look.ink
            name.textAlignment = .center
            plus.tintColor = Look.ink
            for part in [box, name] { part.translatesAutoresizingMaskIntoConstraints = false; contentView.addSubview(part) }
            for part in [badge, plus] {
                part.translatesAutoresizingMaskIntoConstraints = false
                box.addSubview(part)
                part.centerXAnchor.constraint(equalTo: box.centerXAnchor).isActive = true
                part.centerYAnchor.constraint(equalTo: box.centerYAnchor).isActive = true
            }
            NSLayoutConstraint.activate([
                box.topAnchor.constraint(equalTo: contentView.topAnchor),
                box.centerXAnchor.constraint(equalTo: contentView.centerXAnchor),
                box.widthAnchor.constraint(equalToConstant: 56),
                box.heightAnchor.constraint(equalToConstant: 56),
                name.topAnchor.constraint(equalTo: box.bottomAnchor, constant: 8),
                name.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: -8),   // into the gaps: most names then fit
                name.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: 8),
                name.bottomAnchor.constraint(equalTo: contentView.bottomAnchor),
            ])
            isAccessibilityElement = true
            accessibilityTraits = .button
        }
        required init?(coder: NSCoder) { fatalError() }

        override var isHighlighted: Bool { didSet { alpha = isHighlighted ? 0.5 : 1 } }

        func show(_ site: (url: String, title: String)?) {
            badge.isHidden = site == nil
            plus.isHidden = site != nil
            name.text = site.map { $0.title.isEmpty ? $0.url : $0.title } ?? Core.word("Add a site")
            accessibilityLabel = name.text
            if let site { badge.show(site.url, site.title) }
        }
    }
}

/// The background of a new tab, and of the tab grid when it is asked to be behind that too.
final class Backdrop: UIView {
    private let wall = CAGradientLayer(), photo = UIImageView(), veil = UIView()
    /// Whether light words are read on it.
    private(set) var dark = false
    private(set) var picture: UIImage?
    private var worn = ""
    /// What the background is now, in words, for the tests: its kind, value, strength, and how much of it is veiled.
    var wearing: String { worn.split(separator: " ").prefix(3).joined(separator: " ") + " veil \(veil.isHidden ? 0 : Int(((veil.backgroundColor?.cgColor.alpha ?? 0) * 100).rounded()))" }

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
        layer.addSublayer(wall)
        wall.startPoint = CGPoint(x: 0.33, y: 0.03)   // the desktop's 160 degrees
        wall.endPoint = CGPoint(x: 0.67, y: 0.97)
        photo.contentMode = .scaleAspectFill
        photo.clipsToBounds = true
        for part in [photo, veil] {
            part.frame = bounds
            part.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            part.isHidden = true
            addSubview(part)
        }
    }
    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        wall.frame = bounds
        CATransaction.commit()
    }

    /// The background chosen, as the desktop draws it: none, a colour, a gradient or a picture, under a veil of the
    /// plain ground as strong as the strength leaves it. By night a light colour is only a tint. `noir`: private's own.
    func dress(_ prefs: [String: Any], night: Bool, noir secret: Bool) {
        let kind = secret ? "gradient" : prefs["wall"] as? String ?? "gradient", value = secret ? "noir" : prefs["wall_value"] as? String ?? ""
        let strength = secret ? 1 : CGFloat(prefs["wall_strength"] as? Double ?? 1)
        let stamp = kind == "picture" ? (try? FileManager.default.attributesOfItem(atPath: Core.dir.appendingPathComponent(Wall.file).path)[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0 : 0
        let what = "\(kind) \(value) \(strength) \(night) \(secret) \(stamp)"
        guard what != worn else { return }
        worn = what
        let ground: UInt32 = night ? 0x1c1c1c : 0xffffff
        var top = ground, end = ground, light = Wall.light(ground)
        picture = nil
        switch kind {
        case "colour":
            let c = Wall.hex(value) ?? ground
            (top, end, light) = (c, c, Wall.light(c))
        case "gradient":
            let one = Wall.all.first { $0.id == value } ?? Wall.all[0]
            (top, end, light) = (one.top, one.end, one.dark ? 0.2 : 0.8)
        case "picture":
            picture = UIImage(contentsOfFile: Core.dir.appendingPathComponent(Wall.file).path)?.preparingForDisplay()
            light = picture.map { Self.isDark($0) ? 0.2 : 0.8 } ?? light
        default: break
        }
        let dim: CGFloat = night && light >= 0.5 && kind != "none" ? 0.16 : 1
        if dim < 1 { light *= 0.16 }
        light = light * strength + Wall.light(ground) * (1 - strength)
        dark = secret || light < 0.5
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        wall.colors = [Wall.colour(top, dim: dim).cgColor, Wall.colour(end, dim: dim).cgColor]
        CATransaction.commit()
        photo.image = picture
        photo.isHidden = picture == nil
        // Over a picture, a little of the ground so that the sites' names are read; and what the strength leaves.
        let over = picture == nil ? 1 - strength : 1 - strength * (night ? 0.5 : 0.75)
        veil.isHidden = over < 0.01
        veil.backgroundColor = picture == nil ? Wall.colour(ground).withAlphaComponent(over) : UIColor(white: dark ? 0 : 1, alpha: over)
    }

    private static func isDark(_ image: UIImage) -> Bool {
        var one = [UInt8](repeating: 0, count: 4)
        guard let small = image.cgImage, let at = CGContext(data: &one, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
        at.interpolationQuality = .medium
        at.draw(small, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        return 0.2126 * Double(one[0]) + 0.7152 * Double(one[1]) + 0.0722 * Double(one[2]) < 128
    }

}

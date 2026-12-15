import UIKit

/// The new tab: a background, and the sites of the bookmarks' Home folder within the thumb's reach.
/// The bar lies over it, as clear as the background lets it be.
final class NewTab: UIView, UICollectionViewDelegate {
    var onOpen: (String) -> Void = { _ in }
    var onAdd: () -> Void = {}
    /// Said at the top: at night a private one looks like any other.
    var secret = false { didSet { heading.isHidden = !secret } }
    private let heading = UILabel()
    private let wall = CAGradientLayer()
    private var sites: [(url: String, title: String)] = []
    private var rows: UICollectionViewDiffableDataSource<Int, String>!
    private(set) var list: UICollectionView!
    private static let add = "+"

    override init(frame: CGRect) {
        super.init(frame: frame)
        layer.addSublayer(wall)
        heading.text = Look.privately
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
        NSLayoutConstraint.activate([
            heading.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: 16),
            heading.leadingAnchor.constraint(equalTo: safeAreaLayoutGuide.leadingAnchor, constant: 16),
            heading.trailingAnchor.constraint(equalTo: safeAreaLayoutGuide.trailingAnchor, constant: -16),
            list.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor),
            list.leadingAnchor.constraint(equalTo: safeAreaLayoutGuide.leadingAnchor),
            list.trailingAnchor.constraint(equalTo: safeAreaLayoutGuide.trailingAnchor),
            list.bottomAnchor.constraint(equalTo: safeAreaLayoutGuide.bottomAnchor, constant: -Look.bar),
        ])
        let cell = UICollectionView.CellRegistration<Tile, String> { [weak self] cell, _, url in
            cell.show(self?.sites.first { $0.url == url })
        }
        rows = UICollectionViewDiffableDataSource(collectionView: list) { $0.dequeueConfiguredReusableCell(using: cell, for: $1, item: $2) }
        fill()
    }
    required init?(coder: NSCoder) { fatalError() }

    var names: String { sites.map(\.title).joined(separator: ",") }

    func fill() {
        sites = (Core.ask("tiles")["tiles"] as? [[String: Any]] ?? []).map { ($0["url"] as? String ?? "", $0["title"] as? String ?? "") }
        var now = NSDiffableDataSourceSnapshot<Int, String>()
        now.appendSections([0])
        var seen = Set<String>()
        now.appendItems(sites.map(\.url).filter { seen.insert($0).inserted } + (sites.count < 12 ? [Self.add] : []))
        rows.apply(now, animatingDifferences: false)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        wall.frame = bounds
        // Wheat by day and noir by night, at the desktop's 160 degrees (src/view.rs, GRADIENTS).
        let night = traitCollection.userInterfaceStyle == .dark
        wall.colors = (night ? [0x1e, 0x0b].map { UIColor(white: $0 / 255, alpha: 1).cgColor }
                             : [UIColor(red: 1, green: 0xf8 / 255, blue: 0xee / 255, alpha: 1).cgColor, UIColor(red: 0xfe / 255, green: 0xda / 255, blue: 0xb8 / 255, alpha: 1).cgColor])
        wall.startPoint = CGPoint(x: 0.33, y: 0.03)
        wall.endPoint = CGPoint(x: 0.67, y: 0.97)
        CATransaction.commit()
    }

    override func traitCollectionDidChange(_ before: UITraitCollection?) {
        super.traitCollectionDidChange(before)
        setNeedsLayout()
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
        private let box = UIView(), badge = Badge(), name = UILabel(), plus = UIImageView(image: Look.plus)

        override init(frame: CGRect) {
            super.init(frame: frame)
            box.backgroundColor = Look.grey(0xff, 0x26)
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

import UIKit

/// The desktop's greys (src/view.rs, `pal`) and its drawn icons, 24 to see and 44 to touch.
enum Look {
    static func grey(_ light: CGFloat, _ dark: CGFloat) -> UIColor {
        UIColor { UIColor(white: ($0.userInterfaceStyle == .dark ? dark : light) / 255, alpha: 1) }
    }
    static let ground = grey(0xff, 0x1c), ink = grey(0x17, 0xed), wash = grey(0xe7, 0x2d), frame = grey(0xf4, 0x13)
    static let card = grey(0xf6, 0x26), line = grey(0xe8, 0x33), quiet = grey(0x5c, 0xa6)

    /// The bar, wherever there is one: its height, the margin at its sides, and what a finger needs.
    static let bar: CGFloat = 56, side: CGFloat = 8, touch: CGFloat = 44, corner: CGFloat = 16

    /// Strokes on the desktop's 16 by 16 sheet.
    static func icon(_ size: CGFloat, _ strokes: [[(CGFloat, CGFloat)]]) -> UIImage {
        UIGraphicsImageRenderer(size: CGSize(width: size, height: size)).image { _ in
            let path = UIBezierPath(), k = size / 16
            for stroke in strokes {
                path.move(to: CGPoint(x: stroke[0].0 * k, y: stroke[0].1 * k))
                for to in stroke.dropFirst() { path.addLine(to: CGPoint(x: to.0 * k, y: to.1 * k)) }
            }
            path.lineWidth = 1.5
            path.lineCapStyle = .round
            path.lineJoinStyle = .round
            path.stroke()
        }.withRenderingMode(.alwaysTemplate)
    }
    static let back = icon(24, [[(10, 3.5), (5.5, 8), (10, 12.5)]]).imageFlippedForRightToLeftLayoutDirection()
    static let plus = icon(24, [[(8, 3), (8, 13)], [(3, 8), (13, 8)]])
    static let close = icon(16, [[(4, 4), (12, 12)], [(12, 4), (4, 12)]])

    static var privately: String { let word = Core.word("private tab"); return word.prefix(1).localizedUppercase + word.dropFirst() }

    static func font(_ size: CGFloat, _ weight: UIFont.Weight = .regular, _ style: UIFont.TextStyle = .body) -> UIFont {
        UIFontMetrics(forTextStyle: style).scaledFont(for: .systemFont(ofSize: size, weight: weight))
    }
}

/// A site's letter on its own colour: the same site, the same colour, at every start.
final class Badge: UILabel {
    private static let colours: [UInt32] = [0x2F6F4F, 0x16697A, 0xB4531B, 0x254A50, 0x8A4B08]

    init() {
        super.init(frame: .zero)
        font = .systemFont(ofSize: 12, weight: .bold)
        textColor = .white
        textAlignment = .center
        layer.cornerRadius = 8
        clipsToBounds = true
        translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([widthAnchor.constraint(equalToConstant: 24), heightAnchor.constraint(equalToConstant: 24)])
    }
    required init?(coder: NSCoder) { fatalError() }

    func show(_ url: String, _ title: String) {
        text = Core.ask("letter", ["url": url, "title": title])["text"] as? String
        let host = Core.ask("host", ["url": url])["text"] as? String ?? ""
        let c = Self.colours[host.unicodeScalars.reduce(0) { ($0 &* 31 &+ Int($1.value)) & 0xffff } % Self.colours.count]
        backgroundColor = UIColor(red: CGFloat(c >> 16) / 255, green: CGFloat(c >> 8 & 255) / 255, blue: CGFloat(c & 255) / 255, alpha: 1)
    }
}

/// A view whose fine line follows light and dark: a layer's colour does not by itself.
class Card: UIView {
    var colour: UIColor { didSet { setNeedsLayout() } }
    var line: CGFloat? { didSet { setNeedsLayout() } }   // none: one pixel

    init(line colour: UIColor) { self.colour = colour; super.init(frame: .zero) }
    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        layer.borderWidth = line ?? 1 / traitCollection.displayScale
        layer.borderColor = colour.resolvedColor(with: traitCollection).cgColor
    }

    override func traitCollectionDidChange(_ before: UITraitCollection?) {
        super.traitCollectionDidChange(before)
        setNeedsLayout()
    }
}

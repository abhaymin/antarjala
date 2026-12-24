import CryptoKit
import ImageIO
import UIKit

/// The desktop's greys (src/view.rs, `pal`) and its drawn icons, 24 to see and 44 to touch.
enum Look {
    static func grey(_ light: CGFloat, _ dark: CGFloat) -> UIColor {
        UIColor { UIColor(white: ($0.userInterfaceStyle == .dark ? dark : light) / 255, alpha: 1) }
    }
    static let ground = grey(0xff, 0x1c), ink = grey(0x17, 0xed), wash = grey(0xe7, 0x2d), frame = grey(0xf4, 0x13)
    static let card = grey(0xf6, 0x26), line = grey(0xe8, 0x33), quiet = grey(0x5c, 0xa6)
    static let alarm = UIColor.systemRed

    /// The bar, wherever there is one: its height, the margin at its sides, and what a finger needs.
    /// How much larger the reader's text is than the usual, up to twice: icons beside words grow with them.
    static var grown: CGFloat { min(2, max(1, UIFontMetrics(forTextStyle: .body).scaledValue(for: 17, compatibleWith: sized) / 17)) }

    /// The size of the reader's text: chosen in Settings (Easier reading), or else the phone's own.
    static var chosen: UIContentSizeCategory?
    static var size: UIContentSizeCategory { chosen ?? UIApplication.shared.preferredContentSizeCategory }
    static var sized: UITraitCollection { UITraitCollection(preferredContentSizeCategory: size) }
    static func font(_ style: UIFont.TextStyle) -> UIFont { .preferredFont(forTextStyle: style, compatibleWith: sized) }
    /// Settings' text sizes: the app's text, and how much larger pages are drawn.
    static let sizes: [String: (UIContentSizeCategory, CGFloat)] = [
        "large": (.extraExtraLarge, 1.15), "larger": (.accessibilityLarge, 1.35), "largest": (.accessibilityExtraExtraExtraLarge, 1.6)]

    static let bar: CGFloat = 56, strip: CGFloat = 32, side: CGFloat = 8, touch: CGFloat = 44, corner: CGFloat = 16

    /// iOS draws a row of choices too low for a finger, and its words at one size.
    static func fit(_ choices: UISegmentedControl) {
        choices.heightAnchor.constraint(greaterThanOrEqualToConstant: touch).isActive = true
        choices.setTitleTextAttributes([.font: UIFont.preferredFont(forTextStyle: .footnote, compatibleWith: UITraitCollection(preferredContentSizeCategory: min(size, .extraExtraExtraLarge)))], for: .normal)
    }

    /// Strokes on the desktop's 16 by 16 sheet.
    static func icon(_ size: CGFloat, _ strokes: [[(CGFloat, CGFloat)]], filled: Bool = false) -> UIImage {
        drawn(size, filled: filled) { path in strokes.forEach(path.line) }
    }

    static func drawn(_ size: CGFloat, filled: Bool = false, _ draw: (UIBezierPath) -> Void) -> UIImage {
        let path = UIBezierPath()
        draw(path)
        path.apply(CGAffineTransform(scaleX: size / 16, y: size / 16))
        path.lineWidth = 1.5
        path.lineCapStyle = .round
        path.lineJoinStyle = .round
        // Drawn finer than the screen needs, so that the larger sizes of text get sharp icons too.
        let format = UIGraphicsImageRendererFormat.preferred()
        format.scale = 6
        return UIGraphicsImageRenderer(size: CGSize(width: size, height: size), format: format).image { _ in
            if filled { path.fill() }
            path.stroke()
        }.withRenderingMode(.alwaysTemplate)
    }
    static let back = icon(24, [[(10, 3.5), (5.5, 8), (10, 12.5)]]).imageFlippedForRightToLeftLayoutDirection()
    static let plus = icon(24, [[(8, 3), (8, 13)], [(3, 8), (13, 8)]])
    static let close = icon(16, [[(4, 4), (12, 12)], [(12, 4), (4, 12)]])
    static let chevron = icon(16, [[(6, 3.5), (10.5, 8), (6, 12.5)]]).imageFlippedForRightToLeftLayoutDirection()
    static let down = icon(16, [[(3.5, 6), (8, 10.5), (12.5, 6)]])
    static let check = icon(24, [[(3.5, 8.5), (6.5, 11.5), (12.5, 4.5)]])
    static let forward = icon(24, [[(6, 3.5), (10.5, 8), (6, 12.5)]]).imageFlippedForRightToLeftLayoutDirection()
    static let share = icon(24, [[(8, 10), (8, 2.5)], [(4.8, 5.4), (8, 2.2), (11.2, 5.4)], [(3, 9.5), (3, 13.5), (13, 13.5), (13, 9.5)]])
    static let reader = icon(24, [[(3, 4), (13, 4)], [(3, 7), (13, 7)], [(3, 10), (10, 10)], [(3, 13), (8, 13)]])
    static let downloads = icon(24, [[(8, 2.5), (8, 10)], [(4.8, 7.2), (8, 10.4), (11.2, 7.2)], [(3, 13.5), (13, 13.5)]])
    static let pause = icon(24, [[(5.5, 3.5), (5.5, 12.5)], [(10.5, 3.5), (10.5, 12.5)]])
    static let play = icon(24, [[(5, 3), (12.5, 8), (5, 13), (5, 3)]], filled: true).imageFlippedForRightToLeftLayoutDirection()
    static let folder = icon(24, [[(2.5, 4), (6.5, 4), (8, 5.5), (13.5, 5.5), (13.5, 12.5), (2.5, 12.5), (2.5, 4)]])
    private static let band: [(CGFloat, CGFloat)] = [(4.5, 2.5), (11.5, 2.5), (11.5, 13.5), (8, 11), (4.5, 13.5), (4.5, 2.5)]
    static let bookmark = icon(24, [band])
    static let ribbon = icon(16, [band])
    static let bookmarked = icon(24, [band], filled: true)
    static let brush = icon(24, [[(10.5, 2.5), (13.5, 5.5), (6.5, 12.5), (3, 13), (3.5, 9.5), (10.5, 2.5)]])
    static let menu = drawn(24) { for x in [3.5, 8, 12.5] as [CGFloat] { $0.circle(x, 8, 0.35) } }
    static let reload = drawn(24) { $0.arc(8, 8, 5, 0, 314); $0.line([(13, 2.5), (13, 5), (10.5, 5)]) }
    static let find = drawn(24) { $0.circle(7, 7, 4.5); $0.line([(10.5, 10.5), (14, 14)]) }
    static let history = drawn(24) { $0.circle(8, 8, 5.5); $0.line([(8, 5), (8, 8.2), (10, 9.5)]) }
    static let globe = drawn(24) { $0.circle(8, 8, 5.5); $0.line([(2.5, 8), (13.5, 8)]); $0.append(UIBezierPath(ovalIn: CGRect(x: 5.5, y: 2.5, width: 5, height: 11))) }
    static let about = drawn(24) { $0.circle(8, 8, 5.5); $0.line([(8, 7.5), (8, 11)]); $0.circle(8, 5.2, 0.2) }
    static let lock = drawn(24, locked), smallLock = drawn(16, locked)
    static let cloud = drawn(24) {
        $0.line([(4.5, 12.5), (11.5, 12.5)]); $0.arc(11.5, 10, 2.5, 90, -90, clockwise: false, join: true)
        $0.arc(8, 8, 3.5, 0, 180, clockwise: false, join: true); $0.arc(4.5, 10.25, 2.25, 270, 90, clockwise: false, join: true)
    }
    static let spark = icon(24, [[(8, 2), (9.2, 6.8), (14, 8), (9.2, 9.2), (8, 14), (6.8, 9.2), (2, 8), (6.8, 6.8), (8, 2)]])
    static let key = drawn(24) { $0.circle(5, 11, 2.5); $0.line([(6.8, 9.2), (13, 3)]); $0.line([(11, 5), (13, 7)]) }
    static let halves = icon(24, [[(2.5, 3.5), (13.5, 3.5), (13.5, 12.5), (2.5, 12.5), (2.5, 3.5)], [(8, 3.5), (8, 12.5)]])
    static let squares = drawn(24) { path in for x in [3, 9] as [CGFloat] { for y in [3, 9] as [CGFloat] { path.append(UIBezierPath(rect: CGRect(x: x, y: y, width: 4, height: 4))) } } }
    static let moon = drawn(24) { $0.arc(7.63, 8.37, 5, 13, 257); $0.arc(9.5, 6.5, 4.243, 225, 45, clockwise: false, join: true) }
    static let shield = drawn(24) {
        $0.move(to: CGPoint(x: 8, y: 2)); $0.addLine(to: CGPoint(x: 13, y: 4)); $0.addLine(to: CGPoint(x: 13, y: 8))
        $0.addCurve(to: CGPoint(x: 8, y: 14), controlPoint1: CGPoint(x: 13, y: 11), controlPoint2: CGPoint(x: 10.8, y: 13))
        $0.addCurve(to: CGPoint(x: 3, y: 8), controlPoint1: CGPoint(x: 5.2, y: 13), controlPoint2: CGPoint(x: 3, y: 11))
        $0.addLine(to: CGPoint(x: 3, y: 4)); $0.close()
    }
    static let settings = drawn(24) {
        $0.circle(8, 8, 2.2)
        for ray in [[(8, 1.8), (8, 3.4)], [(8, 12.6), (8, 14.2)], [(1.8, 8), (3.4, 8)], [(12.6, 8), (14.2, 8)], [(3.6, 3.6), (4.7, 4.7)],
                    [(11.3, 11.3), (12.4, 12.4)], [(3.6, 12.4), (4.7, 11.3)], [(11.3, 4.7), (12.4, 3.6)]] as [[(CGFloat, CGFloat)]] { $0.line(ray) }
    }
    private static func locked(_ path: UIBezierPath) {
        path.append(UIBezierPath(roundedRect: CGRect(x: 3.5, y: 7.5, width: 9, height: 6), cornerRadius: 1.5))
        path.line([(5.5, 7.5), (5.5, 5.5)]); path.arc(8, 5.5, 2.5, 180, 360, join: true); path.addLine(to: CGPoint(x: 10.5, y: 7.5))
    }

    /// A drawn icon as large as the reader's text has grown, up to twice; drawn again at that size, so it stays sharp.
    static func grow(_ image: UIImage) -> UIImage {
        let g = grown
        guard g > 1 else { return image }
        let size = CGSize(width: (image.size.width * g).rounded(), height: (image.size.height * g).rounded())
        let format = UIGraphicsImageRendererFormat.preferred()
        format.scale = 6
        let big = UIGraphicsImageRenderer(size: size, format: format).image { _ in image.draw(in: CGRect(origin: .zero, size: size)) }.withRenderingMode(.alwaysTemplate)
        return image.flipsForRightToLeftLayoutDirection ? big.imageFlippedForRightToLeftLayoutDirection() : big
    }

    static func font(_ size: CGFloat, _ weight: UIFont.Weight = .regular, _ style: UIFont.TextStyle = .body) -> UIFont {
        UIFontMetrics(forTextStyle: style).scaledFont(for: .systemFont(ofSize: size, weight: weight), compatibleWith: sized)
    }
}

extension UIBezierPath {
    func line(_ points: [(CGFloat, CGFloat)]) {
        move(to: CGPoint(x: points[0].0, y: points[0].1))
        for to in points.dropFirst() { addLine(to: CGPoint(x: to.0, y: to.1)) }
    }
    /// Angles in degrees, from the right and downwards. `join` goes on from where the path is.
    func arc(_ x: CGFloat, _ y: CGFloat, _ r: CGFloat, _ from: CGFloat, _ to: CGFloat, clockwise: Bool = true, join: Bool = false) {
        if !join { move(to: CGPoint(x: x + r * cos(from * .pi / 180), y: y + r * sin(from * .pi / 180))) }
        addArc(withCenter: CGPoint(x: x, y: y), radius: r, startAngle: from * .pi / 180, endAngle: to * .pi / 180, clockwise: clockwise)
    }
    func circle(_ x: CGFloat, _ y: CGFloat, _ r: CGFloat) { append(UIBezierPath(ovalIn: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r))) }
}

/// The sites' own pictures, small, beside the caches. A page sends its own (shared/bridge.js); private pages' are not kept.
@MainActor
enum Icons {
    private static let dir: URL = {
        let dir = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("icons")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }()
    private static var held: [String: UIImage?] = [:]   // nil: looked for, and there is none

    private static func file(_ host: String) -> URL {
        dir.appendingPathComponent(SHA256.hash(data: Data(host.utf8)).prefix(16).map { String(format: "%02x", $0) }.joined())
    }

    static func of(_ host: String) -> UIImage? {
        if let known = held[host] { return known }
        let found = host.isEmpty ? nil : UIImage(contentsOfFile: file(host).path)
        held[host] = found
        return found
    }

    /// The largest picture of those in the file. One too small to be sharp is left: the letter is better.
    static func keep(_ data: Data, _ host: String) {
        guard !host.isEmpty, let source = CGImageSourceCreateWithData(data as CFData, nil) else { return }
        func wide(_ i: Int) -> Int { (CGImageSourceCopyPropertiesAtIndex(source, i, nil) as? [CFString: Any])?[kCGImagePropertyPixelWidth] as? Int ?? 0 }
        guard let best = (0..<CGImageSourceGetCount(source)).max(by: { wide($0) < wide($1) }), wide(best) >= 32,
              let small = CGImageSourceCreateThumbnailAtIndex(source, best, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: 72] as CFDictionary)
        else { return }
        let image = UIImage(cgImage: small)
        held[host] = image
        try? image.pngData()?.write(to: file(host), options: .atomic)
    }

    /// With the history: they say where one has been. Those of the bookmarks and the open tabs stay.
    static func clear(but hosts: [String]) {
        let stay = Set(hosts.map { file($0).lastPathComponent })
        held = [:]
        for name in (try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? [] where !stay.contains(name) {
            try? FileManager.default.removeItem(at: dir.appendingPathComponent(name))
        }
    }
}

/// A site's own picture, else its letter on its own colour: the same site, the same colour, at every start.
final class Badge: UILabel {
    private static let colours: [UInt32] = [0x2F6F4F, 0x16697A, 0xB4531B, 0x254A50, 0x8A4B08]
    private let picture = UIImageView()

    /// `grows`: beside words, it grows with them; on a tile or a tab's card, whose size is its own, it stays.
    private let grown: CGFloat

    init(grows: Bool = true) {
        grown = grows ? Look.grown : 1
        super.init(frame: CGRect(x: 0, y: 0, width: 24, height: 24))
        font = .systemFont(ofSize: 12, weight: .bold)
        textColor = .white
        textAlignment = .center
        layer.cornerRadius = 8
        clipsToBounds = true
        picture.frame = bounds
        picture.contentMode = .scaleAspectFit
        addSubview(picture)
        isAccessibilityElement = false
        translatesAutoresizingMaskIntoConstraints = false
        let side = (24 * grown).rounded()
        font = .systemFont(ofSize: (12 * grown).rounded(), weight: .bold)
        layer.cornerRadius = (8 * grown).rounded()
        picture.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        NSLayoutConstraint.activate([widthAnchor.constraint(equalToConstant: side), heightAnchor.constraint(equalToConstant: side)])
    }
    required init?(coder: NSCoder) { fatalError() }

    func show(_ url: String, _ title: String) {
        let host = Core.ask("host", ["url": url])["text"] as? String ?? ""
        picture.image = Icons.of(host)
        layer.cornerRadius = ((picture.image == nil ? 8 : 4) * grown).rounded()
        text = picture.image == nil ? Core.ask("letter", ["url": url, "title": title])["text"] as? String : nil
        let c = Self.colours[host.unicodeScalars.reduce(0) { ($0 &* 31 &+ Int($1.value)) & 0xffff } % Self.colours.count]
        backgroundColor = picture.image != nil ? .clear : UIColor(red: CGFloat(c >> 16) / 255, green: CGFloat(c >> 8 & 255) / 255, blue: CGFloat(c & 255) / 255, alpha: 1)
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

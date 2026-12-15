import UIKit

/// What is offered while an address is typed, on a card beside the bar: the best next to the field.
final class Offers: UIView {
    enum Pick { case tab(Int), page(URL) }
    var top = false
    private let room = UIScrollView(), all = UIStackView()
    private(set) var rows: [Row] = []

    init() {
        super.init(frame: .zero)
        let card = Card(line: Look.line)
        card.backgroundColor = Look.ground
        card.layer.cornerRadius = Look.corner
        card.clipsToBounds = true
        layer.shadowOpacity = 0.14
        layer.shadowRadius = 16
        layer.shadowOffset = CGSize(width: 0, height: 8)
        all.axis = .vertical
        for (part, home) in [(card, self), (room, card), (all, room)] as [(UIView, UIView)] { part.translatesAutoresizingMaskIntoConstraints = false; home.addSubview(part) }
        for (part, home) in [(card, self), (room, card)] as [(UIView, UIView)] {
            NSLayoutConstraint.activate([
                part.topAnchor.constraint(equalTo: home.topAnchor), part.bottomAnchor.constraint(equalTo: home.bottomAnchor),
                part.leadingAnchor.constraint(equalTo: home.leadingAnchor), part.trailingAnchor.constraint(equalTo: home.trailingAnchor),
            ])
        }
        // As high as its rows, as far as there is room; then it scrolls.
        let whole = room.heightAnchor.constraint(equalTo: all.heightAnchor)
        whole.priority = .defaultHigh
        let least = heightAnchor.constraint(equalToConstant: 0)   // no taller than its rows
        least.priority = .fittingSizeLevel
        least.isActive = true
        NSLayoutConstraint.activate([
            all.topAnchor.constraint(equalTo: room.contentLayoutGuide.topAnchor), all.bottomAnchor.constraint(equalTo: room.contentLayoutGuide.bottomAnchor),
            all.leadingAnchor.constraint(equalTo: room.frameLayoutGuide.leadingAnchor), all.trailingAnchor.constraint(equalTo: room.frameLayoutGuide.trailingAnchor),
            whole,
        ])
    }
    required init?(coder: NSCoder) { fatalError() }

    /// `whole`: the field has been finished from the best of them, which is then marked.
    func show(_ said: [String: Any], _ text: String, whole: Bool, _ pick: @escaping (Pick) -> Void) {
        var made: [Row] = []
        for (i, hit) in (said["hits"] as? [[String: Any]] ?? []).enumerated() {
            guard let at = hit["url"] as? String, let url = URL(string: at) else { continue }
            let badge = Badge(), bare = hit["bare"] as? String ?? at, title = hit["title"] as? String ?? "", tab = hit["tab"] as? Int
            badge.show(at, title)
            // With the largest words "Switch to tab" goes under the name, which then has the line to itself.
            let big = traitCollection.preferredContentSizeCategory.isAccessibilityCategory, switching = tab != nil ? Core.word("Switch to tab") : nil
            let end: Row.End = switching.map { big ? .none : .words($0) } ?? (hit["kind"] as? String == "bookmark" ? .mark(Look.ribbon) : .none)
            let note = big ? [switching, bare].compactMap { $0 }.joined(separator: " · ") : bare
            let row = Row(badge, title.isEmpty ? bare : title, note: note, end, lines: big ? 2 : 1) { pick(tab.map(Pick.tab) ?? .page(url)) }
            if i == 0, whole { row.resting = Look.wash }
            made.append(row)
        }
        if let search = said["search"] as? [String: Any], let url = (search["url"] as? String).flatMap(URL.init) {
            let word = search["label"] as? String ?? ""
            made.append(Row(Row.image(Look.find, Look.quiet), text, note: word, lines: 1) { pick(.page(url)) })
        }
        rows = made
        all.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for row in top ? made : made.reversed() { all.addArrangedSubview(row) }
        isHidden = made.isEmpty
        superview?.layoutIfNeeded()
        room.contentOffset.y = top ? 0 : max(0, room.contentSize.height - room.bounds.height)
    }
}

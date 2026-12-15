import UIKit

/// A switch as drawn: it only shows; the row it is in is what one presses.
final class Switch: UIView {
    var on: Bool { didSet { setNeedsLayout() } }
    private let knob = UIView()

    init(_ on: Bool) {
        self.on = on
        super.init(frame: .zero)
        let g = Look.grown   // as large as the words beside it have grown, up to twice
        layer.cornerRadius = (12 * g).rounded()
        knob.layer.cornerRadius = (8 * g).rounded()
        knob.backgroundColor = Look.ground
        addSubview(knob)
        isUserInteractionEnabled = false
        translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([widthAnchor.constraint(equalToConstant: (40 * g).rounded()), heightAnchor.constraint(equalToConstant: (24 * g).rounded())])
        setContentHuggingPriority(.required, for: .horizontal)
        setContentCompressionResistancePriority(.required, for: .horizontal)
    }
    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        let end = on != (effectiveUserInterfaceLayoutDirection == .rightToLeft), u = bounds.height / 24
        knob.frame = CGRect(x: (end ? 20 : 4) * u, y: 4 * u, width: 16 * u, height: 16 * u)
        backgroundColor = on ? Look.ink : Look.grey(0x5c, 0x8a)
    }
}

/// One line of a menu, a list of settings or suggestions: 56 high, more when the text needs it.
final class Row: UIControl {
    enum End { case none, chevron, on(Bool), check(Bool), words(String), mark(UIImage) }
    let title: String
    private(set) var toggle: Switch?
    private let name = UILabel(), note = UILabel()
    var resting: UIColor = .clear { didSet { backgroundColor = resting } }

    /// `setting`: on a card of Settings, where a note is read as the notes of the choices beside it are.
    init(_ lead: UIView?, _ title: String, note said: String? = nil, _ end: End = .none, destructive: Bool = false, lines: Int = 0, setting: Bool = false, _ act: @escaping () -> Void) {
        self.title = title
        super.init(frame: .zero)
        let words = UIStackView(arrangedSubviews: [name]), line = UIStackView()
        words.axis = .vertical
        words.spacing = 2
        name.text = title
        name.font = Look.font(.body)
        name.textColor = destructive ? Look.alarm : Look.ink
        for label in [name, note] { label.adjustsFontForContentSizeCategory = true; label.numberOfLines = lines }
        if let said {
            note.text = said
            note.font = Look.font(setting ? .subheadline : .footnote)
            note.textColor = Look.quiet
            words.addArrangedSubview(note)
        }
        line.alignment = .center
        line.spacing = 16
        line.isUserInteractionEnabled = false
        if let lead { line.addArrangedSubview(lead) }
        line.addArrangedSubview(words)
        accessibilityTraits = .button
        switch end {
        case .none: break
        case .chevron: line.addArrangedSubview(Self.image(Look.chevron, Look.quiet))
        case .mark(let image): line.addArrangedSubview(Self.image(image, Look.quiet))
        case .check(let on):
            let tick = Self.image(Look.check, Look.ink)
            tick.alpha = on ? 1 : 0   // its room is kept, so that nothing moves
            line.addArrangedSubview(tick)
            if on { accessibilityTraits.insert(.selected) }
        case .on(let on):
            let shown = Switch(on)
            toggle = shown
            // With the largest words the switch goes under them, so that they keep the line's whole width.
            if Look.size.isAccessibilityCategory {
                words.alignment = .leading
                words.setCustomSpacing(8, after: words.arrangedSubviews.last!)
                words.addArrangedSubview(shown)
            } else { line.addArrangedSubview(shown) }
            accessibilityTraits = .toggleButton
            accessibilityValue = on ? "1" : "0"
        case .words(let text):
            let label = UILabel()
            label.text = text
            label.font = Look.font(.footnote)
            label.adjustsFontForContentSizeCategory = true
            label.textColor = Look.quiet
            label.setContentCompressionResistancePriority(.required, for: .horizontal)
            line.addArrangedSubview(label)
        }
        line.translatesAutoresizingMaskIntoConstraints = false
        addSubview(line)
        NSLayoutConstraint.activate([
            heightAnchor.constraint(greaterThanOrEqualToConstant: 56),
            line.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 16),
            line.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -16),
            line.centerYAnchor.constraint(equalTo: centerYAnchor),
            line.topAnchor.constraint(greaterThanOrEqualTo: topAnchor, constant: 8),
        ])
        isAccessibilityElement = true
        accessibilityLabel = [title, said].compactMap { $0 }.joined(separator: ", ")
        addAction(UIAction { _ in act() }, for: .touchUpInside)
    }
    required init?(coder: NSCoder) { fatalError() }

    static func image(_ image: UIImage, _ colour: UIColor) -> UIImageView {
        let view = UIImageView(image: image), grown = Look.grown
        view.tintColor = colour
        if grown > 1 {
            view.contentMode = .scaleAspectFit
            view.translatesAutoresizingMaskIntoConstraints = false
            NSLayoutConstraint.activate([view.widthAnchor.constraint(equalToConstant: (image.size.width * grown).rounded()),
                                         view.heightAnchor.constraint(equalToConstant: (image.size.height * grown).rounded())])
        }
        view.setContentHuggingPriority(.required, for: .horizontal)
        view.setContentCompressionResistancePriority(.required, for: .horizontal)
        return view
    }
    convenience init(_ icon: UIImage, _ title: String, note: String? = nil, _ end: End = .none, setting: Bool = false, _ act: @escaping () -> Void) {
        self.init(Self.image(icon, Look.ink), title, note: note, end, setting: setting, act)
    }

    override var isHighlighted: Bool { didSet { backgroundColor = isHighlighted ? Look.wash : resting } }
    override var isEnabled: Bool { didSet { alpha = isEnabled ? 1 : 0.4 } }
}

/// A line one pixel fine, with the room around it that is asked for.
func hairline(above: CGFloat = 0, side: CGFloat = 0) -> UIView {
    let room = UIView(), line = UIView()
    line.backgroundColor = Look.line
    line.translatesAutoresizingMaskIntoConstraints = false
    room.addSubview(line)
    NSLayoutConstraint.activate([
        line.heightAnchor.constraint(equalToConstant: 1 / max(1, UITraitCollection.current.displayScale)),
        line.leadingAnchor.constraint(equalTo: room.leadingAnchor, constant: side),
        line.trailingAnchor.constraint(equalTo: room.trailingAnchor, constant: -side),
        line.topAnchor.constraint(equalTo: room.topAnchor, constant: above),
        line.bottomAnchor.constraint(equalTo: room.bottomAnchor, constant: -above),
    ])
    return room
}

/// A screen over the pages: Back with the name of what is behind, a title, and what the screen holds.
class Page: UIViewController {
    let name: () -> String, behind: () -> String
    let back = UIButton(type: .system), heading = UILabel()

    init(_ name: @escaping () -> String, behind: @escaping () -> String) {
        self.name = name
        self.behind = behind
        super.init(nibName: nil, bundle: nil)
    }
    required init?(coder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = Look.ground
        var look = UIButton.Configuration.plain()
        look.image = Look.back
        look.imagePadding = 4
        look.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 0, bottom: 0, trailing: 8)
        look.baseForegroundColor = Look.ink
        look.titleTextAttributesTransformer = UIConfigurationTextAttributesTransformer { was in
            var now = was
            now.font = .preferredFont(forTextStyle: .body, compatibleWith: UITraitCollection(preferredContentSizeCategory: min(Look.size, .accessibilityMedium)))
            return now
        }
        back.configuration = look
        back.addAction(UIAction { [weak self] _ in self?.leave() }, for: .touchUpInside)
        heading.font = Look.font(32, .semibold, .largeTitle)
        heading.adjustsFontForContentSizeCategory = true
        heading.textColor = Look.ink
        heading.numberOfLines = 0
        heading.accessibilityTraits = .header
        back.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(back)
        NSLayoutConstraint.activate([
            back.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            back.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: Look.side),
            back.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch),
            back.widthAnchor.constraint(greaterThanOrEqualToConstant: Look.touch),
        ])
        words()
    }

    func words() {
        heading.text = name()
        back.configuration?.title = behind()
        // A button's own picture is not turned for a language read from the right, so it is given the turned one.
        let arrow = Look.grow(Look.back)
        back.configuration?.image = arrow.cgImage.map { UIImage(cgImage: $0, scale: arrow.scale, orientation: Speech.right ? .upMirrored : .up).withRenderingMode(.alwaysTemplate) } ?? arrow
        back.accessibilityLabel = Core.word("Back")
    }

    override func accessibilityPerformEscape() -> Bool { leave(); return true }

    func leave() {
        if let book = navigationController, book.viewControllers.count > 1 { book.popViewController(animated: true) } else { presentingViewController?.dismiss(animated: true) }
    }
}

/// Pages one behind the other, without the system's bar; a swipe from the side still goes back.
final class Book: UINavigationController, UIGestureRecognizerDelegate {
    override func viewDidLoad() {
        super.viewDidLoad()
        setNavigationBarHidden(true, animated: false)
        interactivePopGestureRecognizer?.delegate = self
        modalPresentationStyle = .fullScreen
    }
    func gestureRecognizerShouldBegin(_ one: UIGestureRecognizer) -> Bool { viewControllers.count > 1 }
}

extension UIViewController {
    /// A question with its answers. The last of them is the one the question is about.
    func ask(_ title: String, _ message: String? = nil, fields: [(UITextField) -> Void] = [], yes: String, destructive: Bool = false, _ then: @escaping ([String]) -> Void) {
        let box = UIAlertController(title: title, message: message, preferredStyle: .alert)
        fields.forEach { box.addTextField(configurationHandler: $0) }
        box.addAction(UIAlertAction(title: Core.word("Cancel"), style: .cancel))
        let go = UIAlertAction(title: yes, style: destructive ? .destructive : .default) { [weak box] _ in then(box?.textFields?.map { $0.text ?? "" } ?? []) }
        box.addAction(go)
        if !fields.isEmpty { box.preferredAction = go }
        present(box, animated: true)
    }
}

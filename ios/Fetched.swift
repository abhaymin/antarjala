import UIKit

/// A download on the list: what kind of file, how far it has come and how fast, and the one thing to do with it now.
final class Fetched: UITableViewCell {
    private let kind = UILabel(), tile = UIView(), name = UILabel(), note = UILabel(), bar = UIProgressView(progressViewStyle: .default)
    private let act = UIButton(type: .system)
    private var doing: (() -> Void)?

    override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
        super.init(style: style, reuseIdentifier: reuseIdentifier)
        backgroundColor = .clear
        let press = UIView()
        press.backgroundColor = Look.wash
        selectedBackgroundView = press

        // The file's kind, as its name ends: PDF, ZIP, JPG.
        tile.backgroundColor = Look.wash
        tile.layer.cornerRadius = 10
        tile.layer.cornerCurve = .continuous
        kind.font = Look.font(11, .bold, .caption2)
        kind.adjustsFontForContentSizeCategory = true
        kind.maximumContentSizeCategory = .accessibilityMedium
        kind.textColor = Look.ink
        kind.textAlignment = .center
        kind.adjustsFontSizeToFitWidth = true
        kind.minimumScaleFactor = 0.6
        kind.translatesAutoresizingMaskIntoConstraints = false
        tile.addSubview(kind)
        let side = 40 * Look.grown
        tile.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            tile.widthAnchor.constraint(equalToConstant: side), tile.heightAnchor.constraint(equalToConstant: side),
            kind.leadingAnchor.constraint(equalTo: tile.leadingAnchor, constant: 3), kind.trailingAnchor.constraint(equalTo: tile.trailingAnchor, constant: -3),
            kind.centerYAnchor.constraint(equalTo: tile.centerYAnchor),
        ])

        for (label, style) in [(name, UIFont.TextStyle.body), (note, .footnote)] {
            label.font = Look.font(style)
            label.adjustsFontForContentSizeCategory = true
            label.textColor = label === name ? Look.ink : Look.quiet
        }
        name.lineBreakMode = .byTruncatingMiddle   // a file's name keeps its end: what kind it is
        note.numberOfLines = 0
        bar.progressTintColor = Look.ink
        bar.trackTintColor = Look.line
        bar.layer.cornerRadius = 2
        bar.clipsToBounds = true

        act.tintColor = Look.ink
        act.addAction(UIAction { [weak self] _ in self?.doing?() }, for: .touchUpInside)
        act.setContentHuggingPriority(.required, for: .horizontal)
        NSLayoutConstraint.activate([act.widthAnchor.constraint(equalToConstant: Look.touch), act.heightAnchor.constraint(equalToConstant: Look.touch)])

        let words = UIStackView(arrangedSubviews: [name, bar, note]), line = UIStackView(arrangedSubviews: [tile, words, act])
        words.axis = .vertical
        words.spacing = 4
        words.setCustomSpacing(6, after: name)
        line.spacing = 14
        line.alignment = .center
        line.translatesAutoresizingMaskIntoConstraints = false
        contentView.addSubview(line)
        NSLayoutConstraint.activate([
            line.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: 16),
            line.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -6),
            line.topAnchor.constraint(equalTo: contentView.topAnchor, constant: 10),
            line.bottomAnchor.constraint(equalTo: contentView.bottomAnchor, constant: -10),
            contentView.heightAnchor.constraint(greaterThanOrEqualToConstant: 60),
        ])
    }
    required init?(coder: NSCoder) { fatalError() }

    /// A link pasted in the field, to keep.
    func offer(_ link: String) {
        kind.text = nil
        name.text = link
        name.numberOfLines = 2
        note.text = Core.word("Download this link")
        bar.isHidden = true
        set(Look.downloads, Core.word("Download this link"), nil)
    }

    func show(_ file: String, host: String, _ state: Downloads.State, act: @escaping (Downloads.State) -> Void) {
        let end = (file as NSString).pathExtension.uppercased()
        kind.text = end.isEmpty || end.count > 5 ? "•" : end
        name.text = file
        name.numberOfLines = traitCollection.preferredContentSizeCategory.isAccessibilityCategory ? 3 : 1
        let from = host.isEmpty ? [] : [host]
        switch state {
        case let .going(got, whole, speed):
            bar.isHidden = false
            bar.alpha = 1
            bar.setProgress(whole > 0 ? Float(got) / Float(whole) : 0, animated: false)
            var parts = [whole > 0 ? Core.fill("{got} of {all}", ["got": Self.size(got), "all": Self.size(whole)]) : Self.size(got)]
            if speed > 1 { parts.append(Core.fill("{speed}/s", ["speed": Self.size(Int64(speed))])) }
            if speed > 1, whole > got, let left = Self.time(Double(whole - got) / speed) { parts.append(Core.fill("{time} left", ["time": left])) }
            note.text = parts.joined(separator: " · ")
            set(Look.pause, Core.word("Pause"), { act(state) })
        case let .paused(got, whole):
            bar.isHidden = false
            bar.alpha = 0.4
            bar.setProgress(whole > 0 ? Float(got) / Float(whole) : 0, animated: false)
            note.text = [Core.word("Paused"), whole > 0 ? Core.fill("{got} of {all}", ["got": Self.size(got), "all": Self.size(whole)]) : nil].compactMap { $0 }.joined(separator: " · ")
            set(Look.play, Core.word("Resume"), { act(state) })
        case let .stopped(again):
            bar.isHidden = true
            note.text = ([Core.word("Stopped")] + from).joined(separator: " · ")
            set(again ? Look.reload : nil, Core.word("Try again"), again ? { act(state) } : nil)
        case let .done(size):
            bar.isHidden = true
            note.text = ([Self.size(size)] + from).joined(separator: " · ")
            set(nil, "", nil)
        case .gone:
            bar.isHidden = true
            note.text = ([Core.word("Moved or deleted")] + from).joined(separator: " · ")
            set(nil, "", nil)
        }
        accessibilityValue = note.text
    }

    private func set(_ icon: UIImage?, _ said: String, _ then: (() -> Void)?) {
        act.setImage(icon.map(Look.grow), for: .normal)
        act.accessibilityLabel = said
        act.isHidden = icon == nil
        act.isUserInteractionEnabled = then != nil
        doing = then
    }

    static func size(_ bytes: Int64) -> String {
        let f = ByteCountFormatter()
        f.countStyle = .file
        return f.string(fromByteCount: bytes)
    }

    /// "2 min", "40 s": short, in the reader's language.
    static func time(_ seconds: Double) -> String? {
        guard seconds.isFinite, seconds >= 0, seconds < 360_000 else { return nil }
        let f = DateComponentsFormatter()
        f.unitsStyle = .abbreviated
        f.allowedUnits = seconds >= 3600 ? [.hour, .minute] : seconds >= 60 ? [.minute] : [.second]
        f.maximumUnitCount = 2
        var calendar = Calendar.current
        calendar.locale = Locale(identifier: Speech.now)
        f.calendar = calendar
        return f.string(from: max(1, seconds.rounded()))
    }
}

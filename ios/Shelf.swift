import QuickLook
import UIKit

/// The bookmarks, the history and the downloads: a list, with a field to look in it.
final class Shelf: Page, UITableViewDataSource, UITableViewDelegate, UITextFieldDelegate, QLPreviewControllerDataSource {
    enum Kind { case bookmarks, history, downloads }
    private struct Entry { var url = "", title = "", note = "", file = "", done = true; var last = Date.distantPast }
    private struct Day { var name = "", from = Date.distantPast, entries: [Entry] }

    private let app: Screen, kind: Kind
    let list = UITableView(frame: .zero, style: .plain), field = UITextField(), empty = UILabel()
    private let clear = UIButton(type: .system), top = UIStackView()
    private var days: [Day] = [], asked = 0, looking: URL?
    private let locale = Locale(identifier: Speech.now)

    init(_ app: Screen, _ kind: Kind) {
        self.app = app
        self.kind = kind
        super.init({ kind == .bookmarks ? Core.word("Bookmarks") : kind == .history ? Core.word("History") : Core.word("Downloads") }, behind: { Core.word("Back") })
    }
    required init?(coder: NSCoder) { fatalError() }

    var names: [String] { days.flatMap { $0.entries.map(\.title) } }

    override func viewDidLoad() {
        super.viewDidLoad()
        field.placeholder = kind == .bookmarks ? Core.word("Search bookmarks") : kind == .history ? Core.word("Search history") : Core.word("Search downloads")
        field.attributedPlaceholder = NSAttributedString(string: field.placeholder ?? "", attributes: [.foregroundColor: Look.quiet])
        field.accessibilityLabel = field.placeholder
        field.font = .preferredFont(forTextStyle: .body)
        field.adjustsFontForContentSizeCategory = true
        field.maximumContentSizeCategory = .extraExtraExtraLarge
        field.textColor = Look.ink
        field.tintColor = Look.ink
        field.backgroundColor = Look.wash
        field.layer.cornerRadius = Look.corner
        field.leftView = UIView(frame: CGRect(x: 0, y: 0, width: 16, height: 1))
        field.leftViewMode = .always
        field.clearButtonMode = .always
        field.returnKeyType = .search
        field.autocapitalizationType = .none
        field.autocorrectionType = .no
        field.delegate = self
        field.addAction(UIAction { [weak self] _ in self?.fill() }, for: .editingChanged)
        field.heightAnchor.constraint(equalToConstant: Look.touch).isActive = true

        top.axis = .vertical
        top.spacing = 16
        top.isLayoutMarginsRelativeArrangement = true
        top.insetsLayoutMarginsFromSafeArea = false
        top.directionalLayoutMargins = .init(top: 8, leading: 16, bottom: 8, trailing: 16)
        for part in [heading, field] { top.addArrangedSubview(part) }
        if kind == .history {
            clear.setTitle(Core.word("Clear History"), for: .normal)
            clear.setTitleColor(Look.ink, for: .normal)
            clear.setTitleColor(Look.quiet, for: .disabled)
            clear.titleLabel?.font = .preferredFont(forTextStyle: .body)
            clear.titleLabel?.adjustsFontForContentSizeCategory = true
            clear.titleLabel?.maximumContentSizeCategory = .extraExtraExtraLarge
            clear.addAction(UIAction { [weak self] _ in self?.clearAll() }, for: .touchUpInside)
            clear.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(clear)
            NSLayoutConstraint.activate([
                clear.centerYAnchor.constraint(equalTo: back.centerYAnchor),
                clear.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -16),
                clear.leadingAnchor.constraint(greaterThanOrEqualTo: back.trailingAnchor, constant: 8),
                clear.heightAnchor.constraint(equalToConstant: Look.touch),
            ])
        }

        list.dataSource = self
        list.delegate = self
        list.backgroundColor = .clear
        list.separatorColor = Look.line
        list.separatorInset = UIEdgeInsets(top: 0, left: 56, bottom: 0, right: 0)
        list.keyboardDismissMode = .onDrag
        list.sectionHeaderTopPadding = 0
        list.rowHeight = UITableView.automaticDimension
        list.estimatedRowHeight = 60
        list.register(Cell.self, forCellReuseIdentifier: "cell")
        empty.font = .preferredFont(forTextStyle: .callout)
        empty.adjustsFontForContentSizeCategory = true
        empty.textColor = Look.quiet
        empty.textAlignment = .center
        empty.numberOfLines = 0
        for part in [list, empty] as [UIView] { part.translatesAutoresizingMaskIntoConstraints = false; view.addSubview(part) }
        let safe = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            list.topAnchor.constraint(equalTo: back.bottomAnchor),
            list.leadingAnchor.constraint(equalTo: safe.leadingAnchor),
            list.trailingAnchor.constraint(equalTo: safe.trailingAnchor),
            list.bottomAnchor.constraint(equalTo: view.keyboardLayoutGuide.topAnchor),
            empty.centerXAnchor.constraint(equalTo: safe.centerXAnchor),
            empty.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 32),
            empty.topAnchor.constraint(equalTo: list.topAnchor, constant: 220),
        ])
        list.tableHeaderView = top
        if kind == .downloads { Downloads.shared.onChange = { [weak self] in self?.fill() } }
        fill()
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        let high = top.systemLayoutSizeFitting(CGSize(width: list.bounds.width, height: 0), withHorizontalFittingPriority: .required, verticalFittingPriority: .fittingSizeLevel).height
        if list.bounds.width > 0, abs(top.frame.height - high) > 0.5 || top.frame.width != list.bounds.width {
            top.frame = CGRect(x: 0, y: 0, width: list.bounds.width, height: high)
            list.tableHeaderView = top
        }
    }

    // MARK: What it holds

    func fill() {
        asked += 1
        let now = asked, text = field.text ?? ""
        if kind == .downloads { return show(files(text), text) }
        let history = kind == .history, locale = locale
        Core.later(history ? "history" : "bookmarks", ["text": text]) { said -> [Day] in
            let entries = (said["pages"] as? [[String: Any]] ?? []).map { p -> Entry in
                let bare = p["bare"] as? String ?? "", title = p["title"] as? String ?? ""
                return Entry(url: p["url"] as? String ?? "", title: title.isEmpty ? bare : title, note: bare, last: Date(timeIntervalSince1970: p["last"] as? Double ?? 0))
            }
            guard history else { return entries.isEmpty ? [] : [Day(entries: entries)] }
            let named = DateFormatter()
            (named.locale, named.dateStyle, named.timeStyle, named.doesRelativeDateFormatting) = (locale, .full, .none, true)
            var days: [Day] = []
            for one in entries {
                if let last = days.last, one.last >= last.from { days[days.count - 1].entries.append(one) } else {
                    let from = Calendar.current.startOfDay(for: one.last), name = named.string(from: one.last)
                    days.append(Day(name: name.prefix(1).capitalized(with: locale) + name.dropFirst(), from: from, entries: [one]))
                }
            }
            return days
        } then: { [weak self] days in
            if self?.asked == now { self?.show(days, text) }
        }
    }

    private func files(_ text: String) -> [Day] {
        let sizes = ByteCountFormatter()
        sizes.countStyle = .file
        let files = (Core.ask("downloads")["files"] as? [[String: Any]] ?? []).compactMap { f -> Entry? in
            let name = f["path"] as? String ?? "", done = f["done"] as? Bool ?? false
            guard text.isEmpty || name.localizedCaseInsensitiveContains(text) else { return nil }
            let size = (try? FileManager.default.attributesOfItem(atPath: Downloads.folder.appendingPathComponent(name).path)[.size] as? Int64) ?? nil
            let part = Downloads.shared.part(name)
            let host = Core.ask("host", ["url": f["url"] as? String ?? ""])["text"] as? String ?? ""
            let state = part.map { $0.formatted(.percent.precision(.fractionLength(0)).locale(locale)) } ?? (done ? size.map(sizes.string) : Core.word("Stopped"))
            return Entry(title: name, note: [state, host.isEmpty ? nil : host].compactMap { $0 }.joined(separator: " · "), file: name, done: done && size != nil)
        }
        return files.isEmpty ? [] : [Day(entries: files)]
    }

    private func show(_ now: [Day], _ text: String) {
        days = now
        list.reloadData()
        clear.isEnabled = !now.isEmpty || !text.isEmpty
        empty.isHidden = !now.isEmpty
        empty.text = !text.isEmpty ? Core.fill("Nothing matches “{words}”", ["words": text])
            : kind == .bookmarks ? Core.word("No bookmarks yet") : kind == .history ? Core.word("No history yet") : Core.word("No downloads yet")
        guard kind == .downloads, Downloads.shared.busy else { return }
        let was = asked
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in if self?.asked == was, self?.view.window != nil { self?.fill() } }
    }

    // MARK: Taking away

    private func clearAll() {
        ask(Core.word("Clear History"), yes: Core.word("Delete"), destructive: true) { [weak self] _ in self?.forget(["from": 0]) }
    }

    func forget(_ what: [String: Any]) {
        app.forget(what) { [weak self] in self?.fill() }
    }

    private func remove(_ at: IndexPath) {
        let one = days[at.section].entries[at.row]
        switch kind {
        case .downloads: Downloads.shared.remove(one.file); return
        case .bookmarks: _ = Core.ask("bookmark", ["url": one.url, "on": false]); app.newTab.fill()
        case .history: app.forget(["url": one.url]) {}
        }
        asked += 1   // an answer on its way has it still
        days[at.section].entries.remove(at: at.row)
        if days[at.section].entries.isEmpty {
            days.remove(at: at.section)
            list.deleteSections([at.section], with: .automatic)
        } else { list.deleteRows(at: [at], with: .automatic) }
        if days.isEmpty { show([], field.text ?? "") }
    }

    /// For the test: the nth from the top.
    func remove(_ n: Int) { if let at = place(n) { remove(at) } }
    func open(_ n: Int) { if let at = place(n) { tableView(list, didSelectRowAt: at) } }
    private func place(_ n: Int) -> IndexPath? {
        days.enumerated().flatMap { d in d.element.entries.indices.map { IndexPath(row: $0, section: d.offset) } }.dropFirst(n - 1).first
    }

    // MARK: The list

    func numberOfSections(in _: UITableView) -> Int { days.count }
    func tableView(_: UITableView, numberOfRowsInSection n: Int) -> Int { days[n].entries.count }

    func tableView(_ list: UITableView, cellForRowAt at: IndexPath) -> UITableViewCell {
        let cell = list.dequeueReusableCell(withIdentifier: "cell", for: at) as! Cell, one = days[at.section].entries[at.row]
        cell.show(one.title, one.note, url: kind == .downloads ? nil : one.url, time: kind == .history ? time.string(from: one.last) : nil)
        return cell
    }

    private lazy var time: DateFormatter = {
        let time = DateFormatter()
        (time.locale, time.dateStyle, time.timeStyle) = (locale, .none, .short)
        return time
    }()

    func tableView(_: UITableView, heightForHeaderInSection n: Int) -> CGFloat { days[n].name.isEmpty ? 0 : UITableView.automaticDimension }
    func tableView(_: UITableView, estimatedHeightForHeaderInSection n: Int) -> CGFloat { days[n].name.isEmpty ? 0 : 44 }

    func tableView(_: UITableView, viewForHeaderInSection n: Int) -> UIView? {
        let day = days[n]
        guard !day.name.isEmpty else { return nil }
        let name = UILabel(), shut = UIButton(type: .system), line = UIStackView(arrangedSubviews: [name, shut])
        name.text = day.name
        name.font = Look.font(15, .semibold, .subheadline)
        name.adjustsFontForContentSizeCategory = true
        name.numberOfLines = 0
        name.textColor = Look.ink
        name.accessibilityTraits = .header
        shut.setImage(Look.close, for: .normal)
        shut.tintColor = Look.quiet
        shut.accessibilityLabel = Core.word("Delete") + ", " + day.name
        shut.addAction(UIAction { [weak self] _ in
            self?.ask(day.name, yes: Core.word("Delete"), destructive: true) { _ in
                let to = Calendar.current.date(byAdding: .day, value: 1, to: day.from) ?? day.from
                self?.forget(["from": Int(day.from.timeIntervalSince1970), "to": Int(to.timeIntervalSince1970)])
            }
        }, for: .touchUpInside)
        NSLayoutConstraint.activate([shut.widthAnchor.constraint(equalToConstant: Look.touch), shut.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch)])
        line.backgroundColor = Look.ground
        line.isLayoutMarginsRelativeArrangement = true
        line.insetsLayoutMarginsFromSafeArea = false
        line.directionalLayoutMargins = .init(top: 0, leading: 16, bottom: 0, trailing: 2)
        return line
    }

    func tableView(_ list: UITableView, didSelectRowAt at: IndexPath) {
        list.deselectRow(at: at, animated: true)
        let one = days[at.section].entries[at.row]
        if kind == .downloads {
            guard one.done else { return }
            looking = Downloads.folder.appendingPathComponent(one.file)
            let look = QLPreviewController()
            look.dataSource = self
            present(look, animated: true)
        } else if let url = URL(string: one.url) {
            presentingViewController?.dismiss(animated: true)
            app.load(url)
        }
    }

    func tableView(_: UITableView, trailingSwipeActionsConfigurationForRowAt at: IndexPath) -> UISwipeActionsConfiguration? {
        let away = UIContextualAction(style: .destructive, title: Core.word("Delete")) { [weak self] _, _, done in self?.remove(at); done(true) }
        let all = UISwipeActionsConfiguration(actions: [away])
        all.performsFirstActionWithFullSwipe = kind != .downloads   // a file is gone for good
        return all
    }

    func tableView(_: UITableView, contextMenuConfigurationForRowAt at: IndexPath, point: CGPoint) -> UIContextMenuConfiguration? {
        guard kind != .downloads else { return nil }
        let one = days[at.section].entries[at.row]
        return UIContextMenuConfiguration(identifier: nil, previewProvider: nil) { [weak self] _ in
            guard let self else { return nil }
            let open = { (secret: Bool) in UIAction { [weak self] _ in
                guard let self, let url = URL(string: one.url) else { return }
                self.presentingViewController?.dismiss(animated: true)
                self.app.open(url, secret: secret)
            } }
            let plain = open(false), secret = open(true)
            plain.title = Core.word("Open in a new tab")
            secret.title = Core.word("Open in a private tab")
            return UIMenu(children: [plain, secret,
                UIAction(title: Core.word("Copy Address")) { _ in UIPasteboard.general.string = one.url },
                UIAction(title: Core.word("Add to Home Tiles")) { [weak self] _ in self?.app.addTile(one.url, one.title) },
                UIAction(title: Core.word("Delete"), attributes: .destructive) { [weak self] _ in self?.remove(at) },
            ])
        }
    }

    func textFieldShouldReturn(_ field: UITextField) -> Bool { field.resignFirstResponder() }
    func numberOfPreviewItems(in _: QLPreviewController) -> Int { looking == nil ? 0 : 1 }
    func previewController(_: QLPreviewController, previewItemAt _: Int) -> QLPreviewItem { looking! as NSURL }

    private final class Cell: UITableViewCell {
        private let badge = Badge(), file = Row.image(Look.downloads, Look.ink), name = UILabel(), note = UILabel(), time = UILabel()

        override init(style: UITableViewCell.CellStyle, reuseIdentifier: String?) {
            super.init(style: style, reuseIdentifier: reuseIdentifier)
            backgroundColor = .clear
            let press = UIView()
            press.backgroundColor = Look.wash
            selectedBackgroundView = press
            for (label, style) in [(name, UIFont.TextStyle.body), (note, .footnote), (time, .footnote)] {
                label.font = .preferredFont(forTextStyle: style)
                label.adjustsFontForContentSizeCategory = true
                label.textColor = label === name ? Look.ink : Look.quiet
            }
            note.lineBreakMode = .byTruncatingMiddle
            time.setContentCompressionResistancePriority(.required, for: .horizontal)
            time.setContentHuggingPriority(.required, for: .horizontal)
            // The time stands on the title's line, its letters on the same base.
            let head = UIStackView(arrangedSubviews: [name, time])
            head.spacing = 8
            head.alignment = .firstBaseline
            // With the largest words there is no room beside the title: the time goes under it.
            if UIApplication.shared.preferredContentSizeCategory.isAccessibilityCategory { head.axis = .vertical; head.alignment = .leading; head.spacing = 2 }
            let words = UIStackView(arrangedSubviews: [head, note]), line = UIStackView(arrangedSubviews: [badge, file, words])
            words.axis = .vertical
            words.spacing = 2
            line.spacing = 16
            line.alignment = .center
            line.translatesAutoresizingMaskIntoConstraints = false
            contentView.addSubview(line)
            NSLayoutConstraint.activate([
                line.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: 16),
                line.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -16),
                line.topAnchor.constraint(equalTo: contentView.topAnchor, constant: 8),
                line.bottomAnchor.constraint(equalTo: contentView.bottomAnchor, constant: -8),
                contentView.heightAnchor.constraint(greaterThanOrEqualToConstant: 56),
            ])
        }
        required init?(coder: NSCoder) { fatalError() }

        func show(_ title: String, _ said: String, url: String?, time at: String?) {
            name.text = title
            note.text = said
            time.text = at
            time.isHidden = at == nil
            badge.isHidden = url == nil
            file.isHidden = url != nil
            let big = traitCollection.preferredContentSizeCategory.isAccessibilityCategory
            name.numberOfLines = big ? 3 : 1
            note.numberOfLines = big ? 2 : 1
            // An address keeps its beginning at the left in every language; the line itself starts where the language does.
            let right = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?.effectiveUserInterfaceLayoutDirection == .rightToLeft
            for label in [name, note] { label.textAlignment = right ? .right : .left }
            if let url { badge.show(url, title) }
        }
    }
}

import QuickLook
import UIKit

/// The bookmarks, the history and the downloads: a list, with a field to look in it.
final class Shelf: Page, UITableViewDataSource, UITableViewDelegate, UITextFieldDelegate, QLPreviewControllerDataSource {
    enum Kind { case bookmarks, history, downloads }
    private struct Entry {
        var url = "", title = "", note = "", file = "", done = true; var last = Date.distantPast
        var state = Downloads.State.gone, paste: URL?   // a download's; a link pasted to keep
    }
    private struct Day { var name = "", from = Date.distantPast, entries: [Entry] }

    private let app: Screen, kind: Kind
    let list = UITableView(frame: .zero, style: .plain), field = UITextField(), empty = UILabel()
    private let clear = UIButton(type: .system), top = UIStackView(), sum = UILabel(), told = UIStackView()
    private let dlFilters = UISegmentedControl(items: [Core.word("All"), Core.word("Active"), Core.word("Completed")])
    private var dlFilter = 0
    private var days: [Day] = [], asked = 0, looking: URL?
    private let locale = Locale(identifier: Speech.now)

    init(_ app: Screen, _ kind: Kind) {
        self.app = app
        self.kind = kind
        super.init({ kind == .bookmarks ? Core.word("Bookmarks") : kind == .history ? Core.word("History") : Core.word("Downloads") }, behind: { Core.word("Back") })
    }
    required init?(coder: NSCoder) { fatalError() }

    var names: [String] { days.flatMap { $0.entries.map(\.title) } }
    /// For the test: what the line above the downloads says.
    var sumText: String { sum.isHidden ? "" : sum.text ?? "" }

    override func viewDidLoad() {
        super.viewDidLoad()
        field.placeholder = kind == .bookmarks ? Core.word("Search bookmarks") : kind == .history ? Core.word("Search history") : Core.word("Search downloads or paste a link")
        field.attributedPlaceholder = NSAttributedString(string: field.placeholder ?? "", attributes: [.foregroundColor: Look.quiet])
        field.accessibilityLabel = field.placeholder
        field.font = Look.font(.body)
        field.adjustsFontForContentSizeCategory = true
        field.maximumContentSizeCategory = .accessibilityMedium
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
        field.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch).isActive = true

        top.axis = .vertical
        top.spacing = 16
        top.isLayoutMarginsRelativeArrangement = true
        top.insetsLayoutMarginsFromSafeArea = false
        top.directionalLayoutMargins = .init(top: 8, leading: 16, bottom: 8, trailing: 16)
        for part in [heading, field] { top.addArrangedSubview(part) }
        if kind == .downloads {
            Look.fit(dlFilters)
            dlFilters.selectedSegmentIndex = dlFilter
            dlFilters.addAction(UIAction { [weak self] _ in
                guard let self else { return }
                self.dlFilter = self.dlFilters.selectedSegmentIndex
                self.fill()
            }, for: .valueChanged)
            top.addArrangedSubview(dlFilters)
            // All that is coming, together: how many, how fast.
            sum.font = Look.font(.footnote)
            sum.adjustsFontForContentSizeCategory = true
            sum.textColor = Look.quiet
            sum.numberOfLines = 0
            sum.isHidden = true
            top.addArrangedSubview(sum)
            top.setCustomSpacing(8, after: field)
            told.axis = .vertical
            told.spacing = 8
            top.addArrangedSubview(told)
        }
        if kind != .bookmarks {
            clear.setTitle(kind == .history ? Core.word("Clear history") : Core.word("Clear finished"), for: .normal)
            clear.setTitleColor(Look.ink, for: .normal)
            clear.setTitleColor(Look.quiet, for: .disabled)
            clear.titleLabel?.font = Look.font(.body)
            clear.titleLabel?.adjustsFontForContentSizeCategory = true
            clear.titleLabel?.maximumContentSizeCategory = .accessibilityMedium
            clear.addAction(UIAction { [weak self] _ in self?.clearAll() }, for: .touchUpInside)
            clear.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(clear)
            NSLayoutConstraint.activate([
                clear.centerYAnchor.constraint(equalTo: back.centerYAnchor),
                clear.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -16),
                clear.leadingAnchor.constraint(greaterThanOrEqualTo: back.trailingAnchor, constant: 8),
                clear.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch),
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
        list.register(Fetched.self, forCellReuseIdentifier: "load")
        empty.font = Look.font(.callout)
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
        if kind == .downloads {
            Downloads.shared.onChange = { [weak self] in self?.fill() }
            Downloads.shared.onTick = { [weak self] in self?.tick() }
        }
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
        var files = (Core.ask("downloads")["files"] as? [[String: Any]] ?? []).compactMap { f -> Entry? in
            let name = f["path"] as? String ?? "", url = f["url"] as? String ?? ""
            guard text.isEmpty || name.localizedCaseInsensitiveContains(text) else { return nil }
            let state = Downloads.shared.state(name, done: f["done"] as? Bool ?? false, url: url, size: (f["size"] as? NSNumber)?.int64Value ?? 0, paused: f["paused"] as? Bool ?? false)
            let isDone: Bool = { if case .done = state { return true }; return false }()
            let isActive: Bool = { if case .going = state { return true }; return false }()
            if dlFilter == 1 && !isActive { return nil }
            if dlFilter == 2 && !isDone { return nil }
            let host = Core.ask("host", ["url": url])["text"] as? String ?? ""
            return Entry(url: url, title: name, note: host, file: name, done: isDone, state: state)
        }
        // A link pasted in the field: the first thing on the list is to keep it.
        if let link = URL(string: text.trimmingCharacters(in: .whitespaces)), ["http", "https"].contains(link.scheme?.lowercased() ?? ""), link.host != nil {
            files.insert(Entry(url: link.absoluteString, title: link.absoluteString, paste: link), at: 0)
        }
        return files.isEmpty ? [] : [Day(entries: files)]
    }

    /// How far the ones coming have come, in the rows on screen; nothing else moves.
    private func tick() {
        for at in list.indexPathsForVisibleRows ?? [] {
            guard days.indices.contains(at.section), days[at.section].entries.indices.contains(at.row) else { continue }
            var one = days[at.section].entries[at.row]
            guard one.paste == nil else { continue }
            one.state = Downloads.shared.state(one.file, done: one.done, url: one.url)
            days[at.section].entries[at.row] = one
            (list.cellForRow(at: at) as? Fetched)?.show(one.file, host: one.note, one.state) { [weak self] in self?.act(one, $0) }
        }
        summed()
    }

    /// What could not be finished, and why: each until it is closed.
    private func tell() {
        told.arrangedSubviews.forEach { $0.removeFromSuperview() }
        for (i, said) in Downloads.shared.told.enumerated() {
            let words = UILabel(), shut = UIButton(type: .system), line = UIStackView(arrangedSubviews: [words, shut])
            words.text = said
            words.font = Look.font(.footnote)
            words.adjustsFontForContentSizeCategory = true
            words.textColor = Look.ink
            words.numberOfLines = 0
            shut.setImage(Look.grow(Look.close), for: .normal)
            shut.tintColor = Look.quiet
            shut.accessibilityLabel = Core.word("Close")
            shut.addAction(UIAction { _ in Downloads.shared.read(i) }, for: .touchUpInside)
            NSLayoutConstraint.activate([shut.widthAnchor.constraint(equalToConstant: Look.touch), shut.heightAnchor.constraint(greaterThanOrEqualToConstant: Look.touch)])
            line.alignment = .center
            line.spacing = 8
            line.backgroundColor = Look.wash
            line.layer.cornerRadius = 12
            line.isLayoutMarginsRelativeArrangement = true
            line.directionalLayoutMargins = .init(top: 4, leading: 12, bottom: 4, trailing: 2)
            line.accessibilityElements = [words, shut]
            told.addArrangedSubview(line)
        }
        told.isHidden = told.arrangedSubviews.isEmpty
        view.setNeedsLayout()
    }

    private func summed() {
        let now = Downloads.shared.now
        sum.isHidden = now.count == 0
        sum.text = now.count == 0 ? nil : [Core.fill("{n} downloading", ["n": now.count.formatted(.number.locale(locale))]),
                                           now.speed > 1 ? Core.fill("{speed}/s", ["speed": Fetched.size(Int64(now.speed))]) : nil].compactMap { $0 }.joined(separator: " · ")
    }

    /// The button on a row: pause what is coming, go on with what is paused, try again what stopped.
    private func act(_ one: Entry, _ state: Downloads.State) {
        switch state {
        case .going: Downloads.shared.pause(one.file)
        case .paused, .stopped: Downloads.shared.resume(one.file)
        default: break
        }
    }

    private func show(_ now: [Day], _ text: String) {
        days = now
        list.reloadData()
        clear.isEnabled = !now.isEmpty || !text.isEmpty
        empty.isHidden = !now.isEmpty
        empty.text = !text.isEmpty ? Core.fill("Nothing matches “{words}”", ["words": text])
            : kind == .bookmarks ? Core.word("No bookmarks yet") : kind == .history ? Core.word("No history yet") : Core.word("No downloads yet")
        if kind == .downloads {
            clear.isEnabled = now.contains { $0.entries.contains { $0.done || $0.state == .gone } }
            summed()
            tell()
        }
    }

    // MARK: Taking away

    private func clearAll() {
        // The files stay where they are: only the list is tidied, so nothing is asked.
        if kind == .downloads { return Downloads.shared.tidy() }
        ask(Core.word("Clear history"), yes: Core.word("Delete"), destructive: true) { [weak self] _ in self?.forget(["from": 0]) }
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
        let one = days[at.section].entries[at.row]
        if kind == .downloads {
            let cell = list.dequeueReusableCell(withIdentifier: "load", for: at) as! Fetched
            if let link = one.paste { cell.offer(link.absoluteString) } else { cell.show(one.file, host: one.note, one.state) { [weak self] in self?.act(one, $0) } }
            return cell
        }
        let cell = list.dequeueReusableCell(withIdentifier: "cell", for: at) as! Cell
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
        shut.setImage(Look.grow(Look.close), for: .normal)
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
            if let link = one.paste {
                field.text = ""
                field.resignFirstResponder()
                Downloads.shared.fetch(link)
                return fill()
            }
            switch one.state {
            case .done: look(one.file)
            case .paused, .stopped: act(one, one.state)
            default: break
            }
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
        let one = days[at.section].entries[at.row]
        if kind == .downloads { return one.paste == nil ? fileMenu(one, at) : nil }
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

    // MARK: A download's

    private func look(_ file: String) {
        looking = Downloads.folder.appendingPathComponent(file)
        let look = QLPreviewController()
        look.dataSource = self
        present(look, animated: true)
    }

    /// What can be done with a file, as it stands now.
    private func fileMenu(_ one: Entry, _ at: IndexPath) -> UIContextMenuConfiguration {
        UIContextMenuConfiguration(identifier: nil, previewProvider: nil) { [weak self] _ in
            guard let self else { return nil }
            let file = Downloads.folder.appendingPathComponent(one.file), link = URL(string: one.url)
            var now: [UIMenuElement] = []
            switch one.state {
            case .done:
                now = [
                    UIAction(title: Core.word("Open"), image: Look.downloads) { [weak self] _ in self?.look(one.file) },
                    UIAction(title: Core.word("Share"), image: Look.share) { [weak self] _ in self?.share(file, at) },
                    UIAction(title: Core.word("Save to Files"), image: Look.folder) { [weak self] _ in
                        self?.present(UIDocumentPickerViewController(forExporting: [file], asCopy: true), animated: true)
                    },
                ]
            case .going: now = [UIAction(title: Core.word("Pause"), image: Look.pause) { _ in Downloads.shared.pause(one.file) }]
            case .paused: now = [UIAction(title: Core.word("Resume"), image: Look.play) { _ in Downloads.shared.resume(one.file) }]
            case .stopped(true): now = [UIAction(title: Core.word("Try again"), image: Look.reload) { _ in Downloads.shared.resume(one.file) }]
            default: break
            }
            // The Files app, open at this app's own folder.
            if let files = URL(string: "shareddocuments://" + Downloads.folder.path.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed)!) {
                now.append(UIAction(title: Core.word("Show in Files"), image: Look.folder) { _ in UIApplication.shared.open(files) })
            }
            var from: [UIMenuElement] = []
            if let link, !one.url.isEmpty {
                from = [
                    UIAction(title: Core.word("Copy download link")) { _ in UIPasteboard.general.url = link },
                    UIAction(title: Core.word("Download again"), image: Look.downloads) { _ in Downloads.shared.fetch(link) },
                ]
            }
            var away: [UIMenuElement] = [UIAction(title: Core.word("Remove from list")) { _ in Downloads.shared.forget(one.file) }]
            away.append(UIAction(title: Core.word("Delete file"), attributes: .destructive) { [weak self] _ in
                self?.ask(one.file, yes: Core.word("Delete"), destructive: true) { _ in Downloads.shared.remove(one.file) }
            })
            if case .done = one.state {} else { away.removeFirst() }   // only a finished one leaves its file behind
            return UIMenu(children: [UIMenu(options: .displayInline, children: now), UIMenu(options: .displayInline, children: from), UIMenu(options: .displayInline, children: away)])
        }
    }

    private func share(_ file: URL, _ at: IndexPath) {
        let sheet = UIActivityViewController(activityItems: [file], applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = list.cellForRow(at: at) ?? list
        present(sheet, animated: true)
    }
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
                label.font = Look.font(style)
                label.adjustsFontForContentSizeCategory = true
                label.textColor = label === name ? Look.ink : Look.quiet
            }
            time.setContentCompressionResistancePriority(.required, for: .horizontal)
            time.setContentHuggingPriority(.required, for: .horizontal)
            // The time stands on the title's line, its letters on the same base.
            let head = UIStackView(arrangedSubviews: [name, time])
            head.spacing = 8
            head.alignment = .firstBaseline
            // With the largest words there is no room beside the title: the time goes under it.
            if Look.size.isAccessibilityCategory { head.axis = .vertical; head.alignment = .leading; head.spacing = 2 }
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
            note.numberOfLines = 1
            note.lineBreakMode = url == nil ? .byTruncatingMiddle : .byTruncatingTail   // an address keeps its beginning: whose site it is
            // An address keeps its beginning at the left in every language; the line itself starts where the language does.
            let right = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?.effectiveUserInterfaceLayoutDirection == .rightToLeft
            for label in [name, note] { label.textAlignment = right ? .right : .left }
            if let url { badge.show(url, title) }
        }
    }
}

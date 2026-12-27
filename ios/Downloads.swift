import UIKit
import WebKit

/// What pages give to keep, and links you ask for: each can be paused, go on from where it stopped, or begin
/// again. The files lie in the app's own folder, which the Files app shows; the list is the desktop's
/// downloads.json, with the file's name where the desktop has its path.
@MainActor
final class Downloads: NSObject, WKDownloadDelegate {
    static let shared = Downloads()
    static let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    /// Where a stopped download's place is kept, to go on from; out of the Files app's sight.
    static let places = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Resume", isDirectory: true)

    /// How a file stands. Going and paused say how much of it is here, of how much (0 when not known).
    enum State: Equatable {
        case going(got: Int64, whole: Int64, speed: Double)
        case paused(got: Int64, whole: Int64)
        case stopped(again: Bool)   // again: it can go on, or begin again
        case done(size: Int64)
        case gone                   // done, but the file has been moved or deleted
    }

    private final class One {
        var it: WKDownload?
        let secret: Bool
        var name = "", url = ""
        var got: Int64 = 0, whole: Int64 = 0, speed = 0.0
        var then: (got: Int64, at: Date) = (0, Date())
        var resume: Data?        // where it stopped, to go on from
        var holding = false      // paused by the reader, or for the app being put away; not failed
        var again = false        // gone on with, or begun again: if this fails, the link no longer serves it
        var refused = 0          // what the server said instead of the file, 403, 410…
        init(_ secret: Bool) { self.secret = secret }
    }
    /// The ones coming, by their WebKit download; the ones paused or stopped, by name.
    private var going: [ObjectIdentifier: One] = [:], held: [String: One] = [:]
    var say: (String) -> Void = { _ in }
    /// Something came or went: the list again. Ticked: only how far the ones coming are.
    var onChange: () -> Void = {}
    var onTick: () -> Void = {}
    /// A page to ask for a file with: one of the private tabs', or a plain one.
    var page: (_ secret: Bool) -> WKWebView? = { _ in nil }
    private var clock: Timer?
    /// Paused because the app was put away (the phone locked, another app): said once it is back.
    private var putAway = 0

    /// What went wrong with files that could not be finished, kept until read: a note can go by unseen.
    private(set) var told: [String] = UserDefaults.standard.stringArray(forKey: "downloads.told") ?? []
    func read(_ i: Int) {
        guard told.indices.contains(i) else { return }
        told.remove(at: i)
        UserDefaults.standard.set(told, forKey: "downloads.told")
        onChange()
    }

    override init() {
        super.init()
        // Downloads run only while Antarjāla is on screen: no time asked of iOS to keep going behind other apps
        // or a locked phone. Put away, each is paused where it is, to be resumed from there.
        NotificationCenter.default.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.away() }
        }
        NotificationCenter.default.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.back() }
        }
    }

    private func away() {
        for one in Array(going.values) where !one.name.isEmpty { putAway += 1; pause(one.name) }
    }

    private func back() {
        guard putAway > 0 else { return }
        putAway = 0
        say(Core.word("Downloads were paused while Antarjāla was away. Resume them in Downloads.").replacingOccurrences(of: "Antarjāla", with: Core.name))
    }

    func take(_ download: WKDownload, secret: Bool) {
        let one = One(secret)
        one.url = download.originalRequest?.url?.absoluteString ?? ""
        own(download, one)
    }

    private func own(_ download: WKDownload, _ one: One) {
        one.it = download
        one.holding = false
        one.then = (one.got, Date())
        going[ObjectIdentifier(download)] = one
        download.delegate = self
        keepGoing()
    }

    // MARK: Asked for

    /// A link to keep, from a page's menu or pasted into Downloads.
    func fetch(_ url: URL, secret: Bool = false, from view: WKWebView? = nil) {
        guard let view = view ?? page(secret) else { return }
        view.startDownload(using: URLRequest(url: url)) { [weak self] download in self?.take(download, secret: secret) }
    }

    func pause(_ name: String) {
        guard let one = going.values.first(where: { $0.name == name }), let it = one.it else { return }
        one.holding = true
        it.cancel { [weak self] data in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.going[ObjectIdentifier(it)] = nil
                one.it = nil
                one.speed = 0
                self.keepGoing()
                self.hold(one, data)
                self.note(one, done: false)
            }
        }
    }

    /// Goes on from where it stopped; without a place to go on from, it begins again.
    func resume(_ name: String) {
        guard let one = held[name] ?? kept(name), one.it == nil, let view = page(one.secret) else { return }
        held[name] = nil
        let data = one.resume ?? (try? Data(contentsOf: Self.place(name)))
        if let data {
            one.again = true
            view.resumeDownload(fromResumeData: data) { [weak self] download in
                one.resume = nil
                try? FileManager.default.removeItem(at: Self.place(name))
                self?.own(download, one)
                self?.note(one, done: false)
            }
        } else if let url = URL(string: one.url), !one.url.isEmpty {
            try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(name))
            one.got = 0
            one.again = true
            view.startDownload(using: URLRequest(url: url)) { [weak self] download in self?.own(download, one) }
        }
    }

    /// Stops it and takes it away, the part that came with it.
    func remove(_ name: String) {
        for (id, one) in going where one.name == name { going[id] = nil; one.holding = true; one.it?.cancel { _ in } }
        held[name] = nil
        try? FileManager.default.removeItem(at: Self.place(name))
        try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(name))
        _ = Core.ask("download", ["path": name])
        keepGoing()
        onChange()
    }

    /// Off the list, but the file stays where it is.
    func forget(_ name: String) {
        _ = Core.ask("download", ["path": name])
        onChange()
    }

    /// The finished ones off the list; their files stay.
    func tidy() {
        _ = Core.ask("downloads_tidy")
        onChange()
    }

    // MARK: How each stands

    var busy: Bool { !going.isEmpty }
    /// How many are coming, and how fast all together.
    var now: (count: Int, speed: Double) { (going.count, going.values.reduce(0) { $0 + $1.speed }) }
    /// How much of a file is here, from 0 to 1, while it is coming.
    func part(_ name: String) -> Double? {
        guard let one = going.values.first(where: { $0.name == name }), one.whole > 0 else { return nil }
        return Double(one.got) / Double(one.whole)
    }

    /// A file on the list: from what is coming, what is held, and what the list and the folder say.
    func state(_ name: String, done: Bool, url: String = "", size: Int64 = 0, paused: Bool = false) -> State {
        if let one = going.values.first(where: { $0.name == name }) { return .going(got: one.got, whole: one.whole, speed: one.speed) }
        let file = Self.folder.appendingPathComponent(name)
        let here = (try? FileManager.default.attributesOfItem(atPath: file.path)[.size] as? Int64) ?? nil
        if done { return here.map { .done(size: $0) } ?? .gone }
        if let one = held[name] {
            return one.holding || one.resume != nil ? .paused(got: one.got, whole: one.whole) : .stopped(again: !one.url.isEmpty)
        }
        let place = FileManager.default.fileExists(atPath: Self.place(name).path)
        if paused, place { return .paused(got: here ?? 0, whole: size) }
        return .stopped(again: place || !url.isEmpty)
    }

    // MARK: WebKit's

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String, completionHandler: @escaping (URL?) -> Void) {
        guard let one = going[ObjectIdentifier(download)] else { return completionHandler(nil) }
        // Not the file but the server's refusal: a link that has run out, or was never ours to have.
        if let http = response as? HTTPURLResponse, http.statusCode >= 400 {
            one.refused = http.statusCode
            if one.name.isEmpty { one.name = fit(suggestedFilename) }
            return completionHandler(nil)
        }
        // Begun again: the same name, the old part away.
        if one.name.isEmpty { one.name = fit(suggestedFilename) } else { try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(one.name)) }
        one.url = one.secret ? "" : (response.url?.absoluteString ?? one.url)
        one.whole = max(0, response.expectedContentLength)
        note(one, done: false)
        say(Core.fill("Downloading {name}", ["name": one.name]))
        completionHandler(Self.folder.appendingPathComponent(one.name))
    }

    func downloadDidFinish(_ download: WKDownload) {
        guard let one = going.removeValue(forKey: ObjectIdentifier(download)) else { return }
        one.it = nil
        let size = (try? FileManager.default.attributesOfItem(atPath: Self.folder.appendingPathComponent(one.name).path)[.size] as? Int64) ?? 0
        // Gone on with from where it stopped, iOS keeps whatever the server answers, even a refusal: a file
        // that came back empty, or shorter than it said it would be, never finished.
        if one.again, size == 0 || (one.whole > 0 && size < one.whole) {
            return fail(one, Core.word("The link has expired or is no longer allowed"))
        }
        one.got = size
        note(one, done: true)
        keepGoing()
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        say(Core.fill("Done: {name}", ["name": one.name]))
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        guard let one = going.removeValue(forKey: ObjectIdentifier(download)) else { return }
        one.it = nil
        one.speed = 0
        keepGoing()
        guard !one.holding else { return }   // paused or taken away: said already
        // The connection went, but the file can go on from here: paused, for the reader to resume.
        if let resumeData, one.refused == 0, !one.name.isEmpty {
            one.holding = true
            hold(one, resumeData)
            note(one, done: false)
            return say(Core.fill("Download paused: {why}", ["why": error.localizedDescription]))
        }
        // It cannot go on: the link has run out (most do, after a while), the server refused it, or nothing of it
        // can be kept. Cleared, the part that came with it too, and the reader told why.
        let why = one.refused > 0 || one.again ? Core.word("The link has expired or is no longer allowed") : error.localizedDescription
        fail(one, why)
    }

    private func fail(_ one: One, _ why: String) {
        keepGoing()
        let name = one.name.isEmpty ? (URL(string: one.url)?.lastPathComponent ?? "") : one.name
        if !one.name.isEmpty {
            held[one.name] = nil
            try? FileManager.default.removeItem(at: Self.place(one.name))
            try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(one.name))
            _ = Core.ask("download", ["path": one.name])
        }
        let said = Core.fill("{name} couldn't finish: {why}. It was removed; download it again from its page.", ["name": name, "why": why])
        told.insert(said, at: 0)
        told = Array(told.prefix(5))
        UserDefaults.standard.set(told, forKey: "downloads.told")
        onChange()
        say(said)
    }

    // MARK: Inside

    private static func place(_ name: String) -> URL { places.appendingPathComponent(name + ".resume") }

    /// Kept to go on from: on disk, but a private tab's only for as long as the app is open.
    private func hold(_ one: One, _ data: Data?) {
        one.resume = data
        held[one.name] = one
        guard let data, !one.secret else { return }
        try? FileManager.default.createDirectory(at: Self.places, withIntermediateDirectories: true)
        try? data.write(to: Self.place(one.name), options: .completeFileProtectionUntilFirstUserAuthentication)
    }

    /// One left from before the app last closed: a page's address to begin from, or a place to go on from.
    private func kept(_ name: String) -> One? {
        guard let f = (Core.ask("downloads")["files"] as? [[String: Any]])?.first(where: { $0["path"] as? String == name }) else { return nil }
        let one = One(false)
        (one.name, one.url) = (name, f["url"] as? String ?? "")
        one.whole = (f["size"] as? NSNumber)?.int64Value ?? 0
        return one
    }

    private func note(_ one: One, done: Bool) {
        // A private tab's file is the person's to find, but not where it came from.
        var said: [String: Any] = ["path": one.name, "url": one.secret ? "" : one.url, "done": done, "paused": !done && one.holding]
        let size = done ? one.got : one.whole
        if size > 0 { said["size"] = size }
        _ = Core.ask("download", said)
        onChange()
    }

    /// While something is coming: how far each has come, twice a second.
    private func keepGoing() {
        if going.isEmpty {
            clock?.invalidate()
            clock = nil
            return
        }
        guard clock == nil else { return }
        clock = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.tick() } }
    }

    private func tick() {
        let now = Date()
        for one in going.values {
            guard let it = one.it else { continue }
            one.got = max(one.got, it.progress.completedUnitCount)
            if it.progress.totalUnitCount > 0 { one.whole = it.progress.totalUnitCount }
            let gap = now.timeIntervalSince(one.then.at)
            guard gap >= 0.4 else { continue }
            let quick = Double(one.got - one.then.got) / gap
            // Smoothed, so the time left does not leap about.
            one.speed = one.speed == 0 ? quick : one.speed * 0.7 + quick * 0.3
            one.then = (one.got, now)
        }
        onTick()
    }

    /// A name that stays in the folder, shows in it, and is nobody else's.
    private func fit(_ given: String) -> String {
        var name = given.components(separatedBy: CharacterSet(charactersIn: "/\\:").union(.controlCharacters)).joined(separator: "_")
        while name.hasPrefix(".") { name.removeFirst() }
        if name.isEmpty { name = "download" }
        let end = (name as NSString).pathExtension, start = String((name as NSString).deletingPathExtension.prefix(120))
        var fits = end.isEmpty ? start : "\(start).\(end)", n = 2
        let listed = Set((Core.ask("downloads")["files"] as? [[String: Any]] ?? []).compactMap { $0["path"] as? String })
        while FileManager.default.fileExists(atPath: Self.folder.appendingPathComponent(fits).path) || listed.contains(fits)
                || going.values.contains(where: { $0.name == fits }) || held[fits] != nil {
            fits = end.isEmpty ? "\(start) \(n)" : "\(start) \(n).\(end)"
            n += 1
        }
        return fits
    }
}

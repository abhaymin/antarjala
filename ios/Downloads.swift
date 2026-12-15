import UIKit
import WebKit

/// What pages give to keep. The files lie in the app's own folder, which the Files app shows; the list is the
/// desktop's downloads.json, with the file's name where the desktop has its path.
@MainActor
final class Downloads: NSObject, WKDownloadDelegate {
    static let shared = Downloads()
    static let folder = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]

    private final class Going { let it: WKDownload; let secret: Bool; var name = "", url = ""; init(_ it: WKDownload, _ secret: Bool) { self.it = it; self.secret = secret } }
    private var going: [ObjectIdentifier: Going] = [:]
    var say: (String) -> Void = { _ in }
    var onChange: () -> Void = {}

    func take(_ download: WKDownload, secret: Bool) {
        going[ObjectIdentifier(download)] = Going(download, secret)
        download.delegate = self
    }

    /// How much of a file is here, from 0 to 1, while it is coming.
    func part(_ name: String) -> Double? { going.values.first { $0.name == name }?.it.progress.fractionCompleted }
    var busy: Bool { !going.isEmpty }

    /// A name that stays in the folder, shows in it, and is nobody else's.
    private func fit(_ given: String) -> String {
        var name = given.components(separatedBy: CharacterSet(charactersIn: "/\\:").union(.controlCharacters)).joined(separator: "_")
        while name.hasPrefix(".") { name.removeFirst() }
        if name.isEmpty { name = "download" }
        let end = (name as NSString).pathExtension, start = String((name as NSString).deletingPathExtension.prefix(120))
        var fits = end.isEmpty ? start : "\(start).\(end)", n = 2
        while FileManager.default.fileExists(atPath: Self.folder.appendingPathComponent(fits).path) || going.values.contains(where: { $0.name == fits }) {
            fits = end.isEmpty ? "\(start) \(n)" : "\(start) \(n).\(end)"
            n += 1
        }
        return fits
    }

    private func note(_ one: Going, done: Bool) {
        // A private tab's file is the person's to find, but not where it came from.
        _ = Core.ask("download", ["path": one.name, "url": one.secret ? "" : one.url, "done": done])
        onChange()
    }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String, completionHandler: @escaping (URL?) -> Void) {
        guard let one = going[ObjectIdentifier(download)] else { return completionHandler(nil) }
        one.name = fit(suggestedFilename)
        one.url = response.url?.absoluteString ?? ""
        note(one, done: false)
        say(Core.fill("Downloading {name}", ["name": one.name]))
        completionHandler(Self.folder.appendingPathComponent(one.name))
    }

    func downloadDidFinish(_ download: WKDownload) {
        guard let one = going.removeValue(forKey: ObjectIdentifier(download)) else { return }
        note(one, done: true)
        say(Core.fill("Done: {name}", ["name": one.name]))
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        guard let one = going.removeValue(forKey: ObjectIdentifier(download)) else { return }
        if !one.name.isEmpty {
            try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(one.name))
            note(one, done: false)
        }
        say(Core.fill("Download stopped: {why}", ["why": error.localizedDescription]))
    }

    func remove(_ name: String) {
        for (id, one) in going where one.name == name { going[id] = nil; one.it.cancel { _ in } }
        try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(name))
        _ = Core.ask("download", ["path": name])
        onChange()
    }
}

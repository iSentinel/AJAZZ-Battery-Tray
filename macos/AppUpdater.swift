import AppKit
import CryptoKit
import Foundation

/// Release tag such as "v0.3.0" or "v0.3.0-beta.60", compared by numbers.
struct ReleaseTag: Comparable {
    let major: Int
    let minor: Int
    let patch: Int
    /// Beta number, or nil for a stable release.
    let beta: Int?

    /// Accept only the project's own tag format; anything else returns nil.
    init?(_ text: String) {
        let pattern = #"^v?(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-beta\.([1-9][0-9]*))?$"#
        guard text.count <= 80,
              let regex = try? NSRegularExpression(pattern: pattern),
              let match = regex.firstMatch(
                in: text, range: NSRange(text.startIndex..., in: text)) else { return nil }
        func group(_ index: Int) -> Int? {
            guard let range = Range(match.range(at: index), in: text) else { return nil }
            return Int(text[range])
        }
        guard let major = group(1), let minor = group(2), let patch = group(3) else { return nil }
        self.major = major
        self.minor = minor
        self.patch = patch
        self.beta = group(4)
    }

    static func < (lhs: ReleaseTag, rhs: ReleaseTag) -> Bool {
        let left = [lhs.major, lhs.minor, lhs.patch]
        let right = [rhs.major, rhs.minor, rhs.patch]
        if left != right { return left.lexicographicallyPrecedes(right) }
        // A stable release is newer than any beta of the same version.
        switch (lhs.beta, rhs.beta) {
        case let (l?, r?): return l < r
        case (_?, nil): return true
        default: return false
        }
    }
}

/// Pure release-selection and checksum rules, kept apart for the self-test.
enum UpdateRules {
    /// The single release file published for macOS.
    static let zipName = "AJAZZBatteryTray-macOS-universal.zip"
    static let checksumName = "AJAZZBatteryTray-macOS-universal.sha256"
    /// Publisher signature of the checksum file, made with the project's
    /// release key (see docs/UPDATE_CHECKER.md).
    static let signatureName = "AJAZZBatteryTray-macOS-universal.sha256.sig"

    /// One release entry from the GitHub list.
    struct Entry: Decodable {
        let tag_name: String
        let draft: Bool
        let prerelease: Bool
    }

    /// Newest release tag above the installed one. A beta build also
    /// follows beta releases; a stable build follows stable releases only.
    static func newest(installed: ReleaseTag, entries: [Entry]) -> String? {
        let followBeta = installed.beta != nil
        return entries
            .filter { !$0.draft }
            .compactMap { entry -> (String, ReleaseTag)? in
                guard let tag = ReleaseTag(entry.tag_name) else { return nil }
                let allowed = tag.beta != nil ? followBeta : !entry.prerelease
                return allowed && installed < tag ? (entry.tag_name, tag) : nil
            }
            .max { $0.1 < $1.1 }?.0
    }

    /// Read "<64 hex digits>  <file name>" and return the expected hash.
    static func expectedHash(manifest: String, fileName: String) -> String? {
        let line = manifest.trimmingCharacters(in: .whitespacesAndNewlines)
        let parts = line.split(separator: " ", omittingEmptySubsequences: true)
        guard parts.count == 2, parts[1].trimmingCharacters(in: ["*"]) == fileName,
              parts[0].count == 64, parts[0].allSatisfy(\.isHexDigit) else { return nil }
        return parts[0].lowercased()
    }

    /// SHA-256 of the data as lowercase hexadecimal text.
    static func sha256(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }
}

/// Downloads one address into memory and stops as soon as the answer
/// grows past the size limit, so a too large answer is never kept in full.
/// All callbacks run one after another on the session's own queue.
private final class LimitedDownload: NSObject, URLSessionDataDelegate, @unchecked Sendable {
    private let limit: Int
    private let done = DispatchSemaphore(value: 0)
    private var data = Data()
    private var failure: Error?

    init(limit: Int) { self.limit = limit }

    /// Start the request and wait for the end (background thread only).
    /// Cancelling `token` stops the transfer at once.
    func run(_ request: URLRequest, token: CheckToken) throws -> Data {
        try token.stopIfCancelled()
        // A private session without cookies or stored logins.
        let session = URLSession(configuration: .ephemeral, delegate: self, delegateQueue: nil)
        let task = session.dataTask(with: request)
        token.attach(task)
        task.resume()
        done.wait()
        token.attach(nil)
        session.finishTasksAndInvalidate()
        try token.stopIfCancelled()
        if let failure = failure { throw failure }
        return data
    }

    /// Refuse a failed answer, or one that announces a size above the limit.
    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask,
                    didReceive response: URLResponse,
                    completionHandler: @escaping (URLSession.ResponseDisposition) -> Void) {
        if (response as? HTTPURLResponse)?.statusCode != 200 {
            failure = AppUpdater.UpdateError.httpFailure
        } else if response.expectedContentLength > Int64(limit) {
            failure = AppUpdater.UpdateError.tooLarge
        }
        completionHandler(failure == nil ? .allow : .cancel)
    }

    /// Keep each received piece; stop at once when the limit would be passed.
    func urlSession(_ session: URLSession, dataTask: URLSessionDataTask, didReceive piece: Data) {
        guard data.count + piece.count <= limit else {
            failure = AppUpdater.UpdateError.tooLarge
            dataTask.cancel()
            return
        }
        data.append(piece)
    }

    func urlSession(_ session: URLSession, task: URLSessionTask,
                    didCompleteWithError error: Error?) {
        if failure == nil, let error = error { failure = error }
        done.signal()
    }
}

/// Lets the settings switch stop an automatic check that is already running,
/// including the download in progress. Used from the background check and
/// from the main thread, so every change is made under a lock.
final class CheckToken: @unchecked Sendable {
    private let lock = NSLock()
    private var stopped = false
    private var task: URLSessionTask?

    var isCancelled: Bool {
        lock.lock()
        defer { lock.unlock() }
        return stopped
    }

    /// Stop the check and the download that is running now, if any.
    func cancel() {
        lock.lock()
        stopped = true
        let running = task
        lock.unlock()
        running?.cancel()
    }

    /// Remember the download that is running now (nil when it has ended).
    /// A download attached after the check was cancelled is stopped at once.
    func attach(_ newTask: URLSessionTask?) {
        lock.lock()
        task = newTask
        let cancelNow = stopped
        lock.unlock()
        if cancelNow { newTask?.cancel() }
    }

    /// Stop the background work here if the check was cancelled.
    func stopIfCancelled() throws {
        if isCancelled { throw AppUpdater.UpdateError.cancelled }
    }
}

/// Checks GitHub releases, downloads a newer macOS build, verifies it and,
/// after the user agrees, replaces this app and starts the new version.
/// Network work runs in the background; every dialog is shown on the main thread.
final class AppUpdater {
    private static let enabledKey = "AutomaticUpdateChecks"
    private static let repository = "https://github.com/iSentinel/AJAZZ-Battery-Tray"
    private static let releasesApi =
        "https://api.github.com/repos/iSentinel/AJAZZ-Battery-Tray/releases?per_page=100"
    // Size limits for the release list, the checksum file and the ZIP.
    private static let listLimit = 4 * 1024 * 1024
    private static let manifestLimit = 1024
    private static let signatureLimit = 4096
    private static let archiveLimit = 100 * 1024 * 1024
    private var timer: Timer?
    private var busy = false
    /// The automatic check running now, if any; turning checks off cancels it.
    private var automaticCheck: CheckToken?

    /// A verified new version waiting in its own temporary folder.
    struct Download {
        let tag: String
        let folder: URL
        let app: URL
    }

    /// Automatic checks are on unless the user turned them off in Settings.
    var automaticChecks: Bool {
        get { UserDefaults.standard.object(forKey: Self.enabledKey) as? Bool ?? true }
        set {
            UserDefaults.standard.set(newValue, forKey: Self.enabledKey)
            schedule()
        }
    }

    /// Version of this build, written into Info.plist by the release build.
    static var installedTag: String {
        Bundle.main.object(forInfoDictionaryKey: "AJAZZReleaseTag") as? String ?? "v0.0.0"
    }

    /// First check one minute after start, then once a day. Call on the main thread.
    func schedule() {
        timer?.invalidate()
        timer = nil
        // A running automatic check is stopped; its result is thrown away.
        automaticCheck?.cancel()
        automaticCheck = nil
        guard automaticChecks else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 60, repeats: false) { [weak self] _ in
            self?.check(manual: false)
            self?.timer = Timer.scheduledTimer(
                withTimeInterval: 24 * 60 * 60, repeats: true) { [weak self] _ in
                self?.check(manual: false)
            }
        }
    }

    /// Look for a newer release. A manual check also reports "no update" and errors.
    /// Call on the main thread.
    func check(manual: Bool) {
        guard !busy, let installed = ReleaseTag(Self.installedTag) else { return }
        busy = true
        let token = CheckToken()
        if !manual { automaticCheck = token }
        DispatchQueue.global(qos: .utility).async {
            let result = Result { try Self.findAndDownload(after: installed, token: token) }
            DispatchQueue.main.async { [weak self] in
                self?.busy = false
                self?.finish(result, manual: manual, token: token)
            }
        }
    }

    private func finish(_ result: Result<Download?, Error>, manual: Bool, token: CheckToken) {
        if !manual { automaticCheck = nil }
        if token.isCancelled {
            // Automatic checks were turned off meanwhile: show nothing, keep nothing.
            if case .success(let found?) = result {
                try? FileManager.default.removeItem(at: found.folder)
            }
            return
        }
        switch result {
        case .success(let found?):
            offerRestart(found)
        case .success(nil):
            if manual { inform(AppText.text("You have the latest version.")) }
        case .failure(let error):
            NSLog("AJAZZ update check failed: \(error)")
            if manual { inform(AppText.text("Update check failed; try again later.")) }
        }
    }

    /// Background step: find a newer tag, then download and verify it.
    private static func findAndDownload(after installed: ReleaseTag,
                                        token: CheckToken) throws -> Download? {
        let list = try download(releasesApi, limit: listLimit, token: token)
        let entries = try JSONDecoder().decode([UpdateRules.Entry].self, from: list)
        guard let tag = UpdateRules.newest(installed: installed, entries: entries) else { return nil }
        let folder = FileManager.default.temporaryDirectory
            .appendingPathComponent("AJAZZBatteryTray-update-\(UUID().uuidString)")
        do {
            return Download(tag: tag, folder: folder,
                            app: try downloadAndVerify(tag: tag, into: folder, token: token))
        } catch {
            try? FileManager.default.removeItem(at: folder)  // nothing is left behind
            throw error
        }
    }

    /// Download the checksum file and its publisher signature and check the
    /// signature; then download the ZIP, compare it with the checksum, unpack
    /// the app and check that it is this app, in the expected version, with
    /// an intact seal.
    private static func downloadAndVerify(tag: String, into folder: URL,
                                          token: CheckToken) throws -> URL {
        let base = repository + "/releases/download/" + tag + "/"
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let manifest = try save(UpdateRules.checksumName, from: base, limit: manifestLimit,
                                in: folder, token: token)
        let signature = try save(UpdateRules.signatureName, from: base, limit: signatureLimit,
                                 in: folder, token: token)
        guard let signers = Bundle.main.url(forResource: "release-signers", withExtension: nil),
              signatureIsValid(file: manifest, signature: signature, signers: signers) else {
            throw UpdateError.badSignature
        }
        let archive = try download(base + UpdateRules.zipName, limit: archiveLimit, token: token)
        guard let expected = UpdateRules.expectedHash(
                manifest: String(decoding: try Data(contentsOf: manifest), as: UTF8.self),
                fileName: UpdateRules.zipName),
              UpdateRules.sha256(archive) == expected else {
            throw UpdateError.checksumMismatch
        }
        try token.stopIfCancelled()
        let zip = folder.appendingPathComponent(UpdateRules.zipName)
        try archive.write(to: zip)
        try run("/usr/bin/ditto", ["-x", "-k", zip.path, folder.path])
        let app = folder.appendingPathComponent("AJAZZ Battery Tray.app")
        try checkBundle(app, tag: tag)
        return app
    }

    /// The new app must carry the same bundle ID, the release tag and a
    /// valid code seal (codesign checks that no file inside was changed).
    private static func checkBundle(_ app: URL, tag: String) throws {
        guard let bundle = Bundle(url: app),
              bundle.bundleIdentifier == Bundle.main.bundleIdentifier,
              bundle.object(forInfoDictionaryKey: "AJAZZReleaseTag") as? String == tag else {
            throw UpdateError.badArchive
        }
        try run("/usr/bin/codesign", ["--verify", "--deep", "--strict", app.path])
    }

    /// True when `signature` is a valid signature of `file` made with a key
    /// listed in `signers` (OpenSSH signature, name and purpose
    /// "ajazz-release"). Only the project's release key is listed there.
    static func signatureIsValid(file: URL, signature: URL, signers: URL) -> Bool {
        let arguments = ["-Y", "verify", "-f", signers.path, "-I", "ajazz-release",
                         "-n", "ajazz-release", "-s", signature.path]
        return (try? run("/usr/bin/ssh-keygen", arguments, input: file)) != nil
    }

    /// Download one file of a release into the folder and return its path.
    private static func save(_ name: String, from base: String, limit: Int,
                             in folder: URL, token: CheckToken) throws -> URL {
        let file = folder.appendingPathComponent(name)
        try download(base + name, limit: limit, token: token).write(to: file)
        return file
    }

    /// Download one address and wait for the answer (background thread only).
    /// Answers larger than `limit` bytes are stopped while they arrive, and
    /// cancelling `token` stops the download. Internal for the self-test.
    static func download(_ address: String, limit: Int, token: CheckToken) throws -> Data {
        guard let url = URL(string: address) else { throw UpdateError.httpFailure }
        var request = URLRequest(url: url, timeoutInterval: 60)
        request.setValue("AJAZZBatteryTray-Updater/1.0", forHTTPHeaderField: "User-Agent")
        return try LimitedDownload(limit: limit).run(request, token: token)
    }

    /// Ask to restart; if the app folder cannot be changed, show the release page instead.
    /// The temporary folder is deleted whenever the update is not started.
    private func offerRestart(_ update: Download) {
        let current = URL(fileURLWithPath: Bundle.main.bundlePath)
        guard FileManager.default.isWritableFile(atPath: current.deletingLastPathComponent().path) else {
            try? FileManager.default.removeItem(at: update.folder)
            inform(AppText.text("Move the app to the Applications folder to install updates automatically."))
            NSWorkspace.shared.open(URL(string: Self.repository + "/releases/tag/" + update.tag)!)
            return
        }
        let alert = NSAlert()
        alert.messageText = AppText.format("Version %@ is downloaded and verified.", update.tag)
        alert.informativeText = AppText.text("Restart now to install it?")
        alert.addButton(withTitle: AppText.text("Restart now"))
        alert.addButton(withTitle: AppText.text("Later"))
        NSApp.activate(ignoringOtherApps: true)
        guard alert.runModal() == .alertFirstButtonReturn else {
            try? FileManager.default.removeItem(at: update.folder)
            return
        }
        do {
            try replaceAndRelaunch(current: current, update: update)
            NSApp.terminate(nil)
        } catch {
            try? FileManager.default.removeItem(at: update.folder)
            inform(AppText.text("The update could not be installed. Download it from the release page."))
        }
    }

    /// Start update-helper.sh (see that file): it waits for this app to quit,
    /// swaps the app with a backup, opens the new version and restores the
    /// old one if anything fails. The helper is copied out of the bundle
    /// first, because the bundle itself is replaced.
    private func replaceAndRelaunch(current: URL, update: Download) throws {
        guard let helper = Bundle.main.url(forResource: "update-helper", withExtension: "sh") else {
            throw UpdateError.badArchive
        }
        let copy = update.folder.appendingPathComponent("update-helper.sh")
        try FileManager.default.copyItem(at: helper, to: copy)
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/sh")
        process.arguments = [copy.path, String(ProcessInfo.processInfo.processIdentifier),
                             update.app.path, current.path]
        try process.run()
    }

    private func inform(_ text: String) {
        let alert = NSAlert()
        alert.messageText = "AJAZZ Battery Tray"
        alert.informativeText = text
        NSApp.activate(ignoringOtherApps: true)
        alert.runModal()
    }

    /// Run a system tool and wait for it; a non-zero exit code is an error.
    /// `input`, when given, is passed to the tool as its standard input.
    private static func run(_ tool: String, _ arguments: [String], input: URL? = nil) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: tool)
        process.arguments = arguments
        if let input = input {
            process.standardInput = try FileHandle(forReadingFrom: input)
        }
        try process.run()
        process.waitUntilExit()
        if process.terminationStatus != 0 { throw UpdateError.badArchive }
    }

    enum UpdateError: Error {
        case httpFailure, tooLarge, checksumMismatch, badArchive, badSignature, cancelled
    }
}

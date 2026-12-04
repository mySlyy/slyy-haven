import Foundation

/// Result of one `havend <args>` run.
struct CLIResult: Sendable {
    let status: Int32
    let stdout: String
    let stderr: String
    var ok: Bool { status == 0 }
    /// What to show the user when the call failed.
    var message: String {
        let e = stderr.trimmingCharacters(in: .whitespacesAndNewlines)
        return e.isEmpty ? stdout.trimmingCharacters(in: .whitespacesAndNewlines) : e
    }
}

/// The tray never talks to the socket itself: grants/decide, grants/revoke and
/// config/* accept only Haven's own executable (development, Linux) or a
/// verified Haven signature (macOS release). Running the bundled `havend` CLI
/// satisfies both, so every action goes through it.
enum HavenCLI {
    /// Output above this is cut off; `grants list` and `doctor` stay far below.
    static let maxOutput = 1 << 20

    /// `Contents/MacOS/havend`; `HAVEN_BIN` overrides it for development.
    static var executableURL: URL? {
        if let p = ProcessInfo.processInfo.environment["HAVEN_BIN"], !p.isEmpty {
            return URL(fileURLWithPath: p)
        }
        return Bundle.main.url(forAuxiliaryExecutable: "havend")
    }

    /// Runs `havend <args>` and waits for it. Blocks the calling thread:
    /// never call it on the main thread of the tray (only `--self-test` does).
    static func runSync(_ args: [String], timeout: TimeInterval = 15) -> CLIResult {
        guard let exe = executableURL else {
            return CLIResult(status: -1, stdout: "", stderr: "havend not found in the app bundle")
        }
        let p = Process()
        p.executableURL = exe
        p.arguments = args
        let out = Pipe()
        let err = Pipe()
        p.standardOutput = out
        p.standardError = err
        p.standardInput = FileHandle.nullDevice
        do {
            try p.run()
        } catch {
            return CLIResult(status: -1, stdout: "", stderr: error.localizedDescription)
        }
        let kill = DispatchWorkItem { if p.isRunning { p.terminate() } }
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + timeout, execute: kill)
        // Drain stderr concurrently so a full pipe cannot stall the child.
        let errBox = DataBox()
        let group = DispatchGroup()
        group.enter()
        DispatchQueue.global(qos: .utility).async {
            errBox.data = err.fileHandleForReading.readDataToEndOfFile()
            group.leave()
        }
        let outData = out.fileHandleForReading.readDataToEndOfFile()
        group.wait()
        p.waitUntilExit()
        kill.cancel()
        return CLIResult(
            status: p.terminationStatus,
            stdout: String(decoding: outData.prefix(maxOutput), as: UTF8.self),
            stderr: String(decoding: errBox.data.prefix(maxOutput), as: UTF8.self))
    }

    /// Runs `havend <args>` on a background queue; `done` runs on the main actor.
    static func run(_ args: [String], timeout: TimeInterval = 15,
                    done: @escaping @MainActor (CLIResult) -> Void) {
        DispatchQueue.global(qos: .utility).async {
            let r = runSync(args, timeout: timeout)
            Task { @MainActor in done(r) }
        }
    }
}

private final class DataBox: @unchecked Sendable {
    var data = Data()
}

/// A consent request waiting for the user (from `havend grants list`).
struct PendingRequest: Equatable, Sendable {
    let id: String
    /// Verified app key, e.g. `team:ABCDE12345/ai.slyy.mailr`, or `exe:<path>`.
    let app: String
    /// Name the app declared itself; shown second, never alone.
    let name: String
    let classes: [String]
    let agent: Bool
}

/// An app with a stored grant.
struct AppGrantInfo: Equatable, Sendable {
    let app: String
    let name: String
    let classes: [String]
    let agent: Bool
    var hasAccess: Bool { agent || !classes.isEmpty }
}

/// Parsed `havend grants list` output (Haven's view: all apps, all pending).
struct GrantsSnapshot: Equatable, Sendable {
    var apps: [AppGrantInfo] = []
    var pending: [PendingRequest] = []

    static func parse(_ text: String) -> GrantsSnapshot? {
        guard let data = text.data(using: .utf8),
              let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let apps = root["apps"] as? [[String: Any]],
              let pending = root["pending"] as? [[String: Any]]
        else { return nil }
        var s = GrantsSnapshot()
        for a in apps {
            guard let key = a["app"] as? String else { continue }
            s.apps.append(AppGrantInfo(
                app: key,
                name: a["name"] as? String ?? key,
                classes: a["classes"] as? [String] ?? [],
                agent: a["agent"] as? Bool ?? false))
        }
        for p in pending {
            guard let id = p["request_id"] as? String, let key = p["app"] as? String else { continue }
            let ask = p["ask"] as? [String: Any] ?? [:]
            s.pending.append(PendingRequest(
                id: id,
                app: key,
                name: p["name"] as? String ?? key,
                classes: ask["classes"] as? [String] ?? [],
                agent: ask["agent"] as? Bool ?? false))
        }
        return s
    }
}

/// Localized text; strings live in Resources/<lang>.lproj/Localizable.strings.
func L(_ key: String) -> String {
    NSLocalizedString(key, comment: "")
}

/// Wording of the consent sheet. The verified app key leads; the name is the
/// app's own claim and is labelled as such.
enum Consent {
    static func classList(_ classes: [String]) -> String {
        classes.joined(separator: ", ")
    }

    static func title(_ r: PendingRequest) -> String {
        let models = !r.classes.isEmpty
        switch (models, r.agent) {
        case (true, true):
            return String(format: L("%@ wants to use AI models (%@) and agent access"), r.name, classList(r.classes))
        case (false, true):
            return String(format: L("%@ wants agent access"), r.name)
        default:
            return String(format: L("%@ wants to use AI models (%@)"), r.name, classList(r.classes))
        }
    }

    static func info(_ r: PendingRequest) -> String {
        var lines: [String] = []
        if r.app.hasPrefix("team:") {
            lines.append(String(format: L("Verified app: %@"), r.app))
        } else {
            lines.append(String(format: L("Unverified app: %@"), r.app))
            lines.append(L("This app has no verified Slyy signature; it is identified by its program path only."))
        }
        lines.append(String(format: L("The name “%@” is how the app describes itself."), r.name))
        if r.agent {
            lines.append(L("Agent access lets the app run Slyy agents for you and offer them its own tools."))
        }
        lines.append(L("You can revoke access at any time from the Slyy Haven menu."))
        return lines.joined(separator: "\n\n")
    }

    static func grantSummary(_ a: AppGrantInfo) -> String {
        var parts: [String] = []
        if !a.classes.isEmpty { parts.append(classList(a.classes)) }
        if a.agent { parts.append(L("agent")) }
        return parts.isEmpty ? L("no access") : parts.joined(separator: ", ")
    }
}

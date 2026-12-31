import Foundation

/// One Haven for all Slyy apps: the first app brings it, the last one to go
/// takes it along.
///
/// Every Slyy app carries a Slyy Haven.app and opens it. That copy puts itself
/// into Applications unless one of the same or a newer version is there. Mac apps
/// go to the Trash without a word, so launchd watches the Applications folders.
extension Installation {
    /// Carried by another app, as `Slyy Writer.app/Contents/Helpers/Slyy Haven.app`.
    var isCarried: Bool { app.deletingLastPathComponent().path.contains(".app/") }

    /// Puts this copy into Applications and returns the Haven to open there.
    /// A newer one stays; one that `isGenuine` refuses is replaced.
    func moveIn(isGenuine: (URL) -> Bool) throws -> URL {
        let files = FileManager.default
        // One at a time: a second app waits here and then finds what the first one
        // put in place. The lock ends with this function, or with the process.
        let lock = open(folders[0].path, O_RDONLY)
        defer { close(lock) }
        flock(lock, LOCK_EX)
        var folder = folders.first { files.isWritableFile(atPath: $0.path) } ?? folders[folders.count - 1]
        for place in folders.reversed() {
            let present = place.appendingPathComponent("Slyy Haven.app")
            guard files.fileExists(atPath: present.path) else { continue }
            if isGenuine(present), !isNewer(than: present) { return present }
            folder = place
        }
        let target = folder.appendingPathComponent("Slyy Haven.app")
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        // On the same volume, so that the swap is one step.
        let copy = folder.appendingPathComponent(".Slyy Haven \(UUID().uuidString).app")
        defer { try? files.removeItem(at: copy) }
        try files.copyItem(at: app, to: copy)
        guard isGenuine(copy) else { throw Havend.Failure(message: "the copy of Slyy Haven is damaged") }
        // macOS has checked this app as part of the one that carries it. With the
        // mark of a download it would run from a random place, not from here.
        #if os(macOS)
        for file in [""] + (try files.subpathsOfDirectory(atPath: copy.path)) {
            removexattr(copy.path + "/" + file, "com.apple.quarantine", XATTR_NOFOLLOW)
        }
        #endif
        if files.fileExists(atPath: target.path) {
            _ = try files.replaceItemAt(target, withItemAt: copy)
        } else {
            try files.moveItem(at: copy, to: target)
        }
        return target
    }

    private func isNewer(than other: URL) -> Bool {
        info("CFBundleShortVersionString", of: other).compare(version, options: .numeric) == .orderedAscending
    }

    private func info(_ key: String, of app: URL) -> String {
        NSDictionary(contentsOf: app.appendingPathComponent("Contents/Info.plist"))?[key] as? String ?? ""
    }

    // MARK: The last app

    static let watchLabel = "ai.slyy.haven.watch"

    var watchAgent: URL { home.appendingPathComponent("Library/LaunchAgents/\(Self.watchLabel).plist") }

    /// Starts this app without a window when something in Applications changes, and at login.
    var watchPlist: NSDictionary {
        [
            "Label": Self.watchLabel,
            "AssociatedBundleIdentifiers": "ai.slyy.haven",
            "ProgramArguments": [app.appendingPathComponent("Contents/MacOS/SlyyHaven").path, "--watch"] as NSArray,
            "WatchPaths": folders.map(\.path) as NSArray,
            "RunAtLoad": true,
        ]
    }

    /// The Slyy apps in the Applications folders and one level below, by bundle identifier.
    func slyyApps() -> [String] {
        var found: [String] = []
        func look(in folder: URL, deeper: Bool) {
            for name in (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? [] {
                let item = folder.appendingPathComponent(name)
                if name.hasSuffix(".app") {
                    let id = info("CFBundleIdentifier", of: item)
                    if id.hasPrefix("ai.slyy."), id != "ai.slyy.haven" { found.append(id) }
                } else if deeper {
                    look(in: item, deeper: false)
                }
            }
        }
        for folder in folders { look(in: folder, deeper: true) }
        return found
    }

    /// The Slyy apps this Mac has had. Without any, Haven was installed on its own and stays.
    private var seenFile: URL { data.appendingPathComponent("apps_seen") }

    var seenApps: [String] {
        (try? String(contentsOf: seenFile, encoding: .utf8))?.components(separatedBy: "\n") ?? []
    }

    func remember(_ apps: [String]) throws {
        let seen = seenApps
        let new = apps.filter { !seen.contains($0) }
        guard !new.isEmpty else { return }
        try (seen + new).joined(separator: "\n").write(to: seenFile, atomically: true, encoding: .utf8)
    }
}

extension HavenModel {
    /// For launchd: removes Haven once no Slyy app is left. It waits first,
    /// because an update takes an app away for a moment. `isElsewhere` finds an app
    /// outside the Applications folders. Returns whether Haven is gone.
    package func removeIfUnused(after wait: TimeInterval, isElsewhere: (String) -> Bool) async throws -> Bool {
        let allowed = (try? await readStatus())?.apps ?? []
        for pause in [0, wait] {
            try await Task.sleep(nanoseconds: UInt64(pause * 1e9))
            let here = installation.slyyApps()
            try? installation.remember(here)
            let known = installation.seenApps + allowed.compactMap(\.bundleID)
            if !here.isEmpty || known.isEmpty || known.contains(where: isElsewhere) { return false }
        }
        _ = try await uninstall()
        return true
    }

    /// Has launchd watch for the last app to go. Haven works without it.
    func startWatching() async {
        guard !isWatching else { return }
        isWatching = true
        // A watch from an earlier Haven may have seen the app that brought this one
        // before there was a folder to write that down.
        try? installation.remember(installation.slyyApps())
        let plist = installation.watchPlist
        guard plist != NSDictionary(contentsOf: installation.watchAgent) else { return }
        _ = try? await launchctl.run(["bootout", watchService])
        guard (try? plist.write(to: installation.watchAgent)) != nil else { return }
        _ = try? await launchctl.run(["bootstrap", "gui/\(getuid())", installation.watchAgent.path])
    }

    /// The last step of an uninstall: it ends this process if launchd started it.
    package func stopWatching() async {
        isWatching = false
        _ = try? await launchctl.run(["bootout", watchService])
    }

    private var watchService: String { "gui/\(getuid())/\(Installation.watchLabel)" }
}

import Foundation

/// What the window shows and what its buttons do.
@MainActor
package final class HavenModel {
    package enum Screen: Equatable {
        case starting
        /// The app runs from the disk image or from Downloads.
        case moveToApplications
        case welcome
        case settingUp
        case setUpFailed
        /// The user turned Haven off in System Settings, Login Items.
        case turnedOff
        case running(HavenStatus)
    }

    /// Called before every change; the app hangs its view updates on it.
    package var willChange: () -> Void = {}
    /// Whether a Slyy Haven.app is signed as this one is.
    package var isGenuine: (URL) -> Bool = { _ in false }
    /// Opens the Haven in Applications and quits this copy.
    package var handOver: (URL) -> Void = { _ in }

    package private(set) var screen = Screen.starting { willSet { willChange() } }
    /// The last thing that went wrong, in `havend`'s words, for support.
    package private(set) var details = "" { willSet { willChange() } }
    /// Haven has been trying to reach the server for a while.
    package private(set) var isStruggling = false { willSet { willChange() } }

    let installation: Installation
    private let havend: Havend
    let launchctl: Havend
    private let isTurnedOff: () -> Bool
    private let patience: TimeInterval
    private var triedSetUp = false
    private var connectingSince: Date?

    /// `isTurnedOff` says whether the user switched the background item off;
    /// `patience` is how long connecting may take before the app offers help.
    package init(
        installation: Installation, havend: Havend, patience: TimeInterval = 10,
        launchctl: Havend = Havend(program: URL(fileURLWithPath: "/bin/launchctl")), isTurnedOff: @escaping () -> Bool
    ) {
        self.launchctl = launchctl
        self.installation = installation
        self.havend = havend
        self.patience = patience
        self.isTurnedOff = isTurnedOff
    }

    /// Looks at the Mac and at the running daemon. Finishes an update on its
    /// own: replacing the app is all the user has to do.
    package func refresh() async {
        guard screen != .settingUp else { return }
        guard installation.isInApplications else {
            // Once by itself; after that the window offers it.
            if installation.isCarried, screen == .starting, (try? moveIn()) != nil { return }
            screen = .moveToApplications
            return
        }
        let agentProgram = installation.agentProgram
        var status: HavenStatus?
        var isBusy = false
        do {
            status = try await readStatus()
        } catch {
            isBusy = (error as? Havend.Failure)?.timedOut == true
            if isBusy { note(error) }
        }
        guard screen != .settingUp else { return }
        let isOurs = agentProgram == installation.program.path
        let isCurrent = agentProgram == nil || (isOurs && status?.version == installation.version)
        if let status, isCurrent {
            show(status)
            if agentProgram != nil { await startWatching() }
        } else if agentProgram == nil {
            screen = .welcome
        } else if isTurnedOff() {
            screen = .turnedOff
        } else if !triedSetUp, !(isOurs && isBusy) {
            // Not when the daemon runs but is slow: setting up restarts it, and
            // the apps would lose their connections.
            await setUp()
        } else if screen != .setUpFailed {
            screen = .setUpFailed
        }
    }

    /// Puts this copy into Applications and hands over to the one there.
    package func moveIn() throws {
        do {
            handOver(try installation.moveIn(isGenuine: isGenuine))
            screen = .settingUp
        } catch {
            note(error)
            throw error
        }
    }

    package func setUp() async {
        triedSetUp = true
        screen = .settingUp
        do {
            // A first start can wait for macOS to create Haven's folders.
            try await havend.run(["install"], timeout: 40)
            let status = try await readStatus()
            guard status.version == installation.version else {
                throw Havend.Failure(message: "havend \(status.version) answers instead of \(installation.version)")
            }
            triedSetUp = false
            show(status)
            await startWatching()
        } catch {
            note(error)
            screen = isTurnedOff() ? .turnedOff : .setUpFailed
        }
    }

    package func connect(with code: PairingCode) async throws {
        do {
            try await havend.run(["pair", "-"], input: code.text, timeout: 60)
        } catch let failure as Havend.Failure {
            note(failure)
            throw PairingProblem(failure)
        }
        await refresh()
    }

    package func disconnect() async throws {
        try await act(["unpair"])
    }

    package func answer(_ request: HavenStatus.Request, allow: Bool) async throws {
        try await act(["grants", allow ? "approve" : "deny", request.id])
    }

    /// Takes the permission away, or forgets a refusal; the app may ask again.
    package func forget(_ app: HavenStatus.App) async throws {
        try await act(["grants", "revoke", app.key])
    }

    /// Removes everything but the app itself. Returns false if the key for the
    /// server could not be removed from the Keychain.
    package func uninstall() async throws -> Bool {
        let keyRemoved = (try? await havend.run(["unpair"])) != nil
        do {
            try await havend.run(["uninstall"])
            if FileManager.default.fileExists(atPath: installation.watchAgent.path) {
                try FileManager.default.removeItem(at: installation.watchAgent)
            }
            try installation.removeData()
        } catch {
            note(error)
            throw error
        }
        return keyRemoved
    }

    private func act(_ arguments: [String]) async throws {
        do {
            try await havend.run(arguments)
        } catch {
            note(error)
            await refresh()
            throw error
        }
        await refresh()
    }

    func readStatus() async throws -> HavenStatus {
        try HavenStatus(json: await havend.run(["status", "--json"]))
    }

    private func show(_ status: HavenStatus) {
        if screen != .running(status) { screen = .running(status) }
        if status.link == .connecting {
            let since = connectingSince ?? Date()
            connectingSince = since
            if !isStruggling, Date().timeIntervalSince(since) >= patience { isStruggling = true }
        } else {
            connectingSince = nil
            if isStruggling { isStruggling = false }
        }
    }

    private func note(_ error: Error) {
        details = (error as? Havend.Failure)?.message ?? error.localizedDescription
    }
}

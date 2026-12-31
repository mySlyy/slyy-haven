import HavenSetup
import ServiceManagement
import SwiftUI

/// `HavenModel` for SwiftUI, and the parts of the app that need AppKit.
@MainActor
final class Haven: ObservableObject {
    enum Dialog { case disconnect, uninstall, failed, uninstalled }

    let model: HavenModel
    @Published var dialog: Dialog?
    /// What is left for the user after uninstalling.
    @Published private(set) var leftovers: [Leftover] = []

    enum Leftover { case app, key }

    init(model: HavenModel) {
        self.model = model
        model.isGenuine = Self.isGenuine
        model.handOver = Self.handOver
        model.willChange = { [weak self] in self?.objectWillChange.send() }
    }

    convenience init() {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String
        let installation = Installation(app: Bundle.main.bundleURL, version: version ?? "")
        self.init(model: HavenModel(
            installation: installation, havend: Havend(program: installation.program),
            isTurnedOff: { SMAppService.statusForLegacyPlist(at: installation.agent) == .requiresApproval }))
    }

    var isPaired: Bool {
        if case .running(let status) = model.screen { status.link != .unpaired } else { false }
    }

    /// Runs one of the model's actions and says so if it did not work.
    func perform(_ action: @escaping @MainActor (HavenModel) async throws -> Void) {
        Task {
            do { try await action(model) } catch { dialog = .failed }
        }
    }

    func uninstall() {
        perform { [self] model in
            if try await !model.uninstall() { leftovers.append(.key) }
            do {
                _ = try await NSWorkspace.shared.recycle([Bundle.main.bundleURL])
            } catch {
                leftovers.append(.app)
            }
            await model.stopWatching()
            if leftovers.isEmpty { NSApp.terminate(nil) } else { dialog = .uninstalled }
        }
    }

    func copyDetails() {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(model.details, forType: .string)
    }

    func openLoginItems() { SMAppService.openSystemSettingsLoginItems() }

    /// Signed by whoever signed this program, as Slyy Haven, and complete.
    private static func isGenuine(_ app: URL) -> Bool {
        var me: SecCode?, program: SecStaticCode?, rule: SecRequirement?, other: SecStaticCode?
        guard SecCodeCopySelf([], &me) == errSecSuccess, let me,
              SecCodeCopyStaticCode(me, [], &program) == errSecSuccess, let program,
              SecCodeCopyDesignatedRequirement(program, [], &rule) == errSecSuccess, let rule,
              SecStaticCodeCreateWithPath(app as CFURL, [], &other) == errSecSuccess, let other
        else { return false }
        let everything = SecCSFlags(rawValue: kSecCSCheckAllArchitectures | kSecCSCheckNestedCode | kSecCSStrictValidate)
        return SecStaticCodeCheckValidity(other, everything, rule) == errSecSuccess
    }

    private static func handOver(to app: URL) {
        // A window of the version before would keep running the old program.
        for old in NSRunningApplication.runningApplications(withBundleIdentifier: "ai.slyy.haven") where old != .current {
            old.terminate()
        }
        let open = NSWorkspace.OpenConfiguration()
        open.createsNewApplicationInstance = true
        NSWorkspace.shared.openApplication(at: app, configuration: open) { _, _ in
            DispatchQueue.main.async { NSApp.terminate(nil) }
        }
    }

    /// Started by launchd: no window. Removes Haven when the last Slyy app is gone.
    /// `--watch 5` waits five seconds instead of five minutes, for the checks.
    static func watch() async {
        let model = Haven().model
        let gone = try? await model.removeIfUnused(after: Double(CommandLine.arguments.last ?? "") ?? 300) { id in
            NSWorkspace.shared.urlsForApplications(withBundleIdentifier: id).contains {
                !$0.path.contains("/.Trash/") && FileManager.default.fileExists(atPath: $0.path)
            }
        }
        guard gone == true else { return }
        try? FileManager.default.trashItem(at: Bundle.main.bundleURL, resultingItemURL: nil)
        await model.stopWatching()
    }
}

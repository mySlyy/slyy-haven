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
            if leftovers.isEmpty { NSApp.terminate(nil) } else { dialog = .uninstalled }
        }
    }

    func copyDetails() {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(model.details, forType: .string)
    }

    func openLoginItems() { SMAppService.openSystemSettingsLoginItems() }

    func openApplications() { NSWorkspace.shared.open(URL(fileURLWithPath: "/Applications")) }
}

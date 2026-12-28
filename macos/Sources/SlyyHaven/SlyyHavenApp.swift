import HavenSetup
import SwiftUI

#if !SNAPSHOTS
@main
#endif
struct SlyyHavenApp: App {
    @NSApplicationDelegateAdaptor private var delegate: AppDelegate
    @StateObject private var haven = Haven()

    var body: some Scene {
        Window("Slyy Haven", id: "main") {
            ContentView()
                .environmentObject(haven)
        }
        .defaultSize(width: ContentView.width, height: ContentView.height)
        .windowResizability(.contentMinSize)
        .commands {
            CommandGroup(after: .appInfo) {
                Divider()
                Button("Disconnect This Mac…") { haven.dialog = .disconnect }
                    .disabled(!haven.isPaired)
                Button("Uninstall Slyy Haven…") { haven.dialog = .uninstall }
                    .disabled(haven.model.screen == .settingUp)
            }
            CommandGroup(replacing: .help) {}
        }
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    /// The daemon does the work; the app is only there while its window is open.
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

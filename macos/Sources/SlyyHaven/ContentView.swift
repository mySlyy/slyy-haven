import HavenSetup
import SwiftUI

struct ContentView: View {
    static let width: CGFloat = 480
    static let height: CGFloat = 460

    @EnvironmentObject private var haven: Haven
    @State private var isChangingServer = false

    var body: some View {
        screen
            .fillsWindow()
            .tint(Color(red: 0x2B / 255, green: 0x3B / 255, blue: 1))
            .task { await keepFresh() }
            // An app's request brings Haven to the front: show it at once.
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
                Task { await haven.model.refresh() }
            }
            .modifier(Dialogs())
    }

    @ViewBuilder private var screen: some View {
        switch haven.model.screen {
        case .starting:
            ProgressView()
        case .settingUp:
            ProgressView("Setting up Haven…")
        case .moveToApplications:
            Message("Move Slyy Haven to Applications",
                    text: "Drag Slyy Haven into your Applications folder, then open it from there.") {
                Button("Open Applications Folder") { haven.openApplications() }
                    .keyboardShortcut(.defaultAction)
            }
        case .welcome:
            Message("Welcome to Slyy Haven",
                    text: "Haven lets the apps on this Mac use AI on your own Slyy server. You decide which apps may do so. Haven works in the background and starts when you log in.") {
                Button("Set Up Haven") { Task { await haven.model.setUp() } }
                    .keyboardShortcut(.defaultAction)
            }
        case .setUpFailed:
            Message("Haven could not start", symbol: "exclamationmark.triangle",
                    text: "Try again. If it still does not work, restart your Mac and open Slyy Haven once more.") {
                Button("Copy Details") { haven.copyDetails() }
                Button("Try Again") { Task { await haven.model.setUp() } }
                    .keyboardShortcut(.defaultAction)
            }
        case .turnedOff:
            Message("Haven is turned off", symbol: "power",
                    text: "Turn it on again in the Login Items settings. Slyy Haven is in the list of apps that may work in the background.") {
                Button("Open Login Items Settings") { haven.openLoginItems() }
                    .keyboardShortcut(.defaultAction)
            }
        case .running(let status):
            running(status)
        }
    }

    @ViewBuilder private func running(_ status: HavenStatus) -> some View {
        if status.link == .unpaired || isChangingServer {
            ConnectView(cancel: status.link == .unpaired ? nil : { isChangingServer = false }) {
                isChangingServer = false
            }
        } else if status.link == .revoked {
            Message("This Mac is no longer connected", symbol: "xmark.circle",
                    text: "Your Slyy server has removed this Mac. To connect it again, ask the person who runs the server for a new pairing code.") {
                Button("Connect Again") { isChangingServer = true }
                    .keyboardShortcut(.defaultAction)
            }
        } else if status.link == .repairNeeded {
            Message("Your server has changed", symbol: "exclamationmark.shield",
                    text: "\(status.host ?? "") does not identify itself as the server you connected to. For your safety, Haven has stopped the connection. Ask the person who runs the server whether this is expected, and for a new pairing code.") {
                Button("Connect Again") { isChangingServer = true }
                    .keyboardShortcut(.defaultAction)
            }
        } else if let request = status.requests.first {
            RequestView(request: request, host: status.host ?? "")
                .id(request.id)
        } else {
            OverviewView(status: status) { isChangingServer = true }
        }
    }

    /// Follows the daemon while somebody can see the window.
    private func keepFresh() async {
        while !Task.isCancelled {
            if haven.model.screen == .starting || NSApp.occlusionState.contains(.visible) {
                await haven.model.refresh()
            }
            try? await Task.sleep(for: .seconds(3))
        }
    }
}

extension View {
    /// Takes the whole window, which never gets smaller than the first screen.
    func fillsWindow() -> some View {
        frame(minWidth: ContentView.width, maxWidth: .infinity, minHeight: ContentView.height, maxHeight: .infinity)
    }
}

/// Since macOS 15 the user can deny an app the local network, and nothing else
/// on the Mac explains why a server in the same building cannot be reached.
struct LocalNetworkHint: View {
    var body: some View {
        if #available(macOS 15, *) {
            Text("If the server is in the same network as this Mac, Slyy Haven must be turned on in System Settings under Privacy & Security, Local Network.")
        }
    }
}

/// A screen that says one thing and offers the next step.
struct Message<Actions: View>: View {
    private let title: LocalizedStringKey
    private let symbol: String?
    private let text: LocalizedStringKey
    private let actions: Actions

    /// Without a symbol the message carries the app's icon.
    init(_ title: LocalizedStringKey, symbol: String? = nil, text: LocalizedStringKey, @ViewBuilder actions: () -> Actions) {
        self.title = title
        self.symbol = symbol
        self.text = text
        self.actions = actions()
    }

    var body: some View {
        VStack(spacing: 0) {
            Spacer()
            Group {
                if let symbol {
                    Image(systemName: symbol)
                        .font(.system(size: 44, weight: .light))
                        .foregroundStyle(.secondary)
                } else {
                    Image(nsImage: NSApp.applicationIconImage)
                        .resizable()
                        .frame(width: 80, height: 80)
                }
            }
            .frame(height: 80)
            .accessibilityHidden(true)
            Text(title)
                .font(.title2.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 12)
            Text(text)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 340)
                .padding(.top, 8)
            Spacer()
            HStack(spacing: 12) { actions }
                .controlSize(.large)
        }
        .multilineTextAlignment(.center)
        .padding(32)
    }
}

/// Questions before something that cannot be taken back, and bad news.
private struct Dialogs: ViewModifier {
    @EnvironmentObject private var haven: Haven

    func body(content: Content) -> some View {
        content
            .alert("Disconnect this Mac?", isPresented: shows(.disconnect)) {
                Button("Disconnect", role: .destructive) { haven.perform { try await $0.disconnect() } }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("Apps can no longer use your Slyy server. To connect again, you need a new pairing code.")
            }
            .alert("Uninstall Slyy Haven?", isPresented: shows(.uninstall)) {
                Button("Uninstall", role: .destructive) { haven.uninstall() }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("This disconnects the Mac, removes Haven with all its settings and permissions, and moves the app to the Trash. Your server lists this Mac until the person who runs it removes it there.")
            }
            .alert("That did not work", isPresented: shows(.failed)) {
                Button("OK", role: .cancel) {}
                Button("Copy Details") { haven.copyDetails() }
            } message: {
                Text("Haven could not make the change. Try again in a moment.")
            }
            .alert("Slyy Haven is uninstalled", isPresented: shows(.uninstalled)) {
                Button("Quit") { NSApp.terminate(nil) }
            } message: {
                leftovers
            }
    }

    private var leftovers: Text {
        let app = Text("Move Slyy Haven from the Applications folder to the Trash yourself.")
        let key = Text("Haven could not disconnect the Mac. Ask the person who runs your Slyy server to remove it there.")
        return switch (haven.leftovers.contains(.app), haven.leftovers.contains(.key)) {
        case (true, true): app + Text(verbatim: "\n\n") + key
        case (true, false): app
        default: key
        }
    }

    private func shows(_ dialog: Haven.Dialog) -> Binding<Bool> {
        Binding { haven.dialog == dialog } set: { if !$0, haven.dialog == dialog { haven.dialog = nil } }
    }
}

import HavenSetup
import SwiftUI

struct ContentView: View {
    static let width: CGFloat = 480
    static let height: CGFloat = 440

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
                    text: "Haven works from your Applications folder, for all Slyy apps on this Mac.") {
                Button("Move to Applications") { haven.perform { try $0.moveIn() } }.primary()
            }
        case .welcome:
            Message("Welcome to Slyy Haven",
                    text: "Haven lets the apps on this Mac use AI on your Slyy server. You decide which apps may do so. Haven works in the background and starts when you log in.") {
                Button("Set Up Haven") { Task { await haven.model.setUp() } }.primary()
            }
        case .setUpFailed:
            Message("Haven could not start", symbol: "exclamationmark.triangle",
                    text: "Try again. If it still does not work, restart your Mac and open Slyy Haven once more.") {
                Button("Copy Details") { haven.copyDetails() }
                Button("Try Again") { Task { await haven.model.setUp() } }.primary()
            }
        case .turnedOff:
            Message("Haven is turned off", symbol: "power",
                    text: "Turn it on again in the Login Items settings. Slyy Haven is in the list of apps that may work in the background.") {
                Button("Open Login Items Settings") { haven.openLoginItems() }.primary()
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
                Button("Enter New Code") { isChangingServer = true }.primary()
            }
        } else if status.link == .repairNeeded {
            Message("Your Slyy server has changed", symbol: "exclamationmark.shield",
                    text: "\(status.host ?? "") does not identify itself as the server you connected to, so Haven has stopped the connection. Ask the person who runs the server whether this is expected, and for a new pairing code.") {
                Button("Enter New Code") { isChangingServer = true }.primary()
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
    /// The button that leads on: it stands out, and Return presses it.
    func primary() -> some View {
        buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
    }

    /// Takes the whole window, which never gets smaller than the first screen.
    func fillsWindow() -> some View {
        frame(minWidth: ContentView.width, maxWidth: .infinity, minHeight: ContentView.height, maxHeight: .infinity)
    }
}

/// What a screen is about.
struct Heading: View {
    let text: LocalizedStringKey

    init(_ text: LocalizedStringKey) { self.text = text }

    var body: some View {
        Text(text)
            .font(.title2.weight(.semibold))
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityAddTraits(.isHeader)
    }
}

/// An explanation in as many lines as it needs.
struct Note: View {
    let text: LocalizedStringKey

    init(_ text: LocalizedStringKey) { self.text = text }

    var body: some View {
        Text(text)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// What to do when the server cannot be reached. Since macOS 15 the user can deny
/// an app the local network, and nothing else on the Mac explains that.
struct UnreachableHint: View {
    var body: some View {
        if #available(macOS 15, *) {
            Text("If the server is in your home or office network, turn on Slyy Haven in System Settings under Privacy & Security, Local Network.")
        }
        Text("If that does not help, ask the person who runs your Slyy server.")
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
            .accessibilityHidden(true)
            Heading(title)
                .padding(.top, 12)
            Note(text)
                .frame(maxWidth: 340)
                .padding(.top, 8)
            Spacer()
            HStack(spacing: 12) { actions }
                .controlSize(.large)
        }
        .multilineTextAlignment(.center)
        .padding(28)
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

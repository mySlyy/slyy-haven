import HavenSetup
import SwiftUI

/// The connection and the apps that may use it.
struct OverviewView: View {
    let status: HavenStatus
    let changeServer: () -> Void

    @EnvironmentObject private var haven: Haven

    var body: some View {
        Form {
            Section {
                LabeledContent {
                    Button("Change…", action: changeServer)
                } label: {
                    Label {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(isConnected ? "Connected" : "Connecting…")
                            Text(verbatim: status.host ?? "").subtitle().textSelection(.enabled)
                        }
                    } icon: {
                        Image(systemName: isConnected ? "checkmark.circle.fill" : "arrow.triangle.2.circlepath")
                            .foregroundStyle(isConnected ? AnyShapeStyle(.green) : AnyShapeStyle(.secondary))
                    }
                }
                if haven.model.isStruggling {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Haven keeps trying. Check your internet connection. If you normally need a VPN or your company network for the server, connect to that first.")
                        LocalNetworkHint()
                    }
                    .foregroundStyle(.secondary)
                }
            } header: {
                Text("Slyy server")
            }
            Section {
                ForEach(status.apps) { app in
                    LabeledContent {
                        Button(app.access.isEmpty ? "Let It Ask Again" : "Remove") {
                            haven.perform { try await $0.forget(app) }
                        }
                        .accessibilityLabel(app.access.isEmpty
                            ? Text("Let \(app.displayName) ask again") : Text("Remove \(app.displayName)"))
                    } label: {
                        Label {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: app.displayName)
                                Text(app.access.isEmpty ? "Not allowed" : "Allowed").subtitle()
                            }
                        } icon: {
                            AppIcon(app: app, size: 28)
                        }
                    }
                }
                if status.apps.isEmpty {
                    Text("No apps yet. Open Mailr and use one of its AI features. Haven then asks you here.")
                        .foregroundStyle(.secondary)
                }
            } header: {
                Text("Apps")
            } footer: {
                Text("You can close this window. Haven keeps working in the background.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .formStyle(.grouped)
    }

    private var isConnected: Bool { status.link == .connected }
}

private extension View {
    func subtitle() -> some View { font(.callout).foregroundStyle(.secondary) }
}

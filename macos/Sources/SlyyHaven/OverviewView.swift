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
                Row {
                    Image(systemName: isConnected ? "checkmark.circle.fill" : isStruggling ? "exclamationmark.triangle.fill" : "arrow.triangle.2.circlepath")
                        .font(.title2)
                        .foregroundStyle(isConnected ? Color.green : isStruggling ? Color.orange : Color.secondary)
                        .accessibilityHidden(true)
                } title: {
                    Text(isConnected ? "Connected" : isStruggling ? "Not connected" : "Connecting…")
                } subtitle: {
                    Text(verbatim: status.host ?? "").textSelection(.enabled)
                } action: {
                    Button("Change…", action: changeServer)
                }
                if isStruggling {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Haven keeps trying. Check your internet connection. If you use a VPN for work, turn it on.")
                        LocalNetworkHint()
                    }
                    .foregroundStyle(.secondary)
                }
            } header: {
                Text("Slyy server")
            }
            Section {
                ForEach(status.apps) { app in
                    Row {
                        AppIcon(app: app, size: 28)
                    } title: {
                        Text(verbatim: app.displayName)
                    } subtitle: {
                        Text(app.access.isEmpty ? "Not allowed" : app.isMissing ? "Allowed, but not on this Mac" : "Allowed")
                    } action: {
                        Button(app.access.isEmpty ? "Let It Ask Again" : "Remove Permission") {
                            haven.perform { try await $0.forget(app) }
                        }
                        .accessibilityLabel(app.access.isEmpty
                            ? Text("Let \(app.displayName) ask again") : Text("Remove permission for \(app.displayName)"))
                    }
                }
                if status.apps.isEmpty {
                    Text("No apps yet. Open Slyy Mailr and use one of its AI features. Haven then asks you here.")
                        .foregroundStyle(.secondary)
                }
            } header: {
                Text("Apps")
            } footer: {
                Text("Haven keeps working when you close this window. To disconnect or uninstall it, use the Slyy Haven menu at the top of the screen.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    // In line with the titles and the content of the sections.
                    .padding(.horizontal, 10)
            }
        }
        .formStyle(.grouped)
    }

    private var isConnected: Bool { status.link == .connected }
    private var isStruggling: Bool { haven.model.isStruggling }
}

/// A line of the overview: icon, two lines of text and what can be done.
private struct Row<Icon: View, Title: View, Subtitle: View, Action: View>: View {
    @ViewBuilder let icon: Icon
    @ViewBuilder let title: Title
    @ViewBuilder let subtitle: Subtitle
    @ViewBuilder let action: Action

    var body: some View {
        HStack(spacing: 10) {
            icon.frame(width: 28, height: 28)
            VStack(alignment: .leading, spacing: 2) {
                title
                subtitle.font(.callout).foregroundStyle(.secondary)
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 12)
            action
        }
    }
}

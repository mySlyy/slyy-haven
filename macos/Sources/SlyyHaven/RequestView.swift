import AppKit
import HavenSetup
import SwiftUI
import UniformTypeIdentifiers

/// An app asks for access to the server.
struct RequestView: View {
    let request: HavenStatus.Request
    let host: String

    @EnvironmentObject private var haven: Haven
    @State private var isAnswering = false

    var body: some View {
        VStack(spacing: 0) {
            Spacer()
            AppIcon(app: request.app, size: 80)
            Text("Allow “\(request.app.displayName)” to use your Slyy server?")
                .font(.title2.weight(.semibold))
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 12)
            Text("The app can then:")
                .foregroundStyle(.secondary)
                .padding(.top, 12)
            VStack(alignment: .leading, spacing: 8) {
                if !request.app.access.classes.isEmpty {
                    Label("send what you are working on to \(host) for an AI answer", systemImage: "arrow.up.circle")
                }
                if request.app.access.agent {
                    Label("let an assistant on the server work with this app’s content", systemImage: "wand.and.rays")
                }
            }
            .labelStyle(.titleAndIcon)
            .multilineTextAlignment(.leading)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.top, 8)
            Text("You can change your decision in Slyy Haven at any time.")
                .foregroundStyle(.secondary)
                .padding(.top, 12)
            Group {
                if let id = request.app.bundleID {
                    Text("Verified Slyy app (\(id))")
                } else {
                    Text("Not a verified app (\(request.app.key))")
                }
            }
            .font(.footnote)
            .foregroundStyle(.secondary)
            .padding(.top, 8)
            Spacer()
            // Neither is the default: Return must not grant access by accident.
            HStack(spacing: 12) {
                Button("Don’t Allow") { answer(allow: false) }
                    .keyboardShortcut(.cancelAction)
                Button("Allow") { answer(allow: true) }
            }
            .controlSize(.large)
            .disabled(isAnswering)
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: 380)
        .padding(32)
    }

    private func answer(allow: Bool) {
        isAnswering = true
        haven.perform { model in
            defer { isAnswering = false }
            try await model.answer(request, allow: allow)
        }
    }
}

/// The app's own icon, found through the identity Haven verified.
struct AppIcon: View {
    let app: HavenStatus.App
    let size: CGFloat

    var body: some View {
        Image(nsImage: app.location.map { NSWorkspace.shared.icon(forFile: $0.path) } ?? NSWorkspace.shared.icon(for: .application))
            .resizable()
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

extension HavenStatus.App {
    var location: URL? {
        bundleID.flatMap { NSWorkspace.shared.urlForApplication(withBundleIdentifier: $0) }
    }

    /// The name in Finder; what the app calls itself only if it is not there.
    var displayName: String {
        guard let location else { return name }
        let shown = FileManager.default.displayName(atPath: location.path)
        return shown.hasSuffix(".app") ? String(shown.dropLast(4)) : shown
    }
}

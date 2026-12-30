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
            AppIcon(app: request.app, size: 64)
            Text("Allow “\(request.app.displayName)” to use your Slyy server?")
                .font(.title2.weight(.semibold))
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 12)
            identity
                .font(.callout)
                .foregroundStyle(.secondary)
                .help(Text(verbatim: request.app.key))
                .padding(.top, 4)
            VStack(alignment: .leading, spacing: 10) {
                if !request.app.access.classes.isEmpty {
                    fact("It can send what you are working on to \(host) to get AI answers.", symbol: "arrow.up.circle")
                }
                if request.app.access.agent {
                    fact("The assistant on the server can search and read content in this app to do your tasks.", symbol: "magnifyingglass")
                }
                fact("The server may pass it on to an AI service on the internet. The person who runs the server chooses which one.", symbol: "server.rack")
            }
            .multilineTextAlignment(.leading)
            .padding(.top, 20)
            Text("You can change your decision in Slyy Haven at any time.")
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 16)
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
        .padding(28)
    }

    @ViewBuilder private var identity: some View {
        if request.app.bundleID != nil {
            Label("Verified Slyy app", systemImage: "checkmark.seal")
        } else {
            Text("Not a verified app (\(request.app.key))")
        }
    }

    private func fact(_ text: LocalizedStringKey, symbol: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Image(systemName: symbol)
                .foregroundStyle(.secondary)
                .frame(width: 20)
                .accessibilityHidden(true)
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
    }

    private func answer(allow: Bool) {
        isAnswering = true
        haven.perform { model in
            defer { isAnswering = false }
            try await model.answer(request, allow: allow)
        }
    }
}

/// The app's own icon, found through the identity Haven verified, or an empty
/// place if the app is no longer on this Mac.
struct AppIcon: View {
    let app: HavenStatus.App
    let size: CGFloat

    var body: some View {
        Group {
            if app.isMissing {
                Image(systemName: "app.dashed")
                    .font(.system(size: size * 0.85, weight: .light))
                    .foregroundStyle(.secondary)
            } else {
                Image(nsImage: icon).resizable()
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    private var icon: NSImage {
        let icon = app.location.map { NSWorkspace.shared.icon(forFile: $0.path) }
            ?? NSWorkspace.shared.icon(for: .applicationBundle)
        // 32 points unless told otherwise, which is blurred when enlarged.
        icon.size = NSSize(width: size, height: size)
        return icon
    }
}

extension HavenStatus.App {
    var location: URL? {
        bundleID.flatMap { NSWorkspace.shared.urlForApplication(withBundleIdentifier: $0) }
    }

    /// A Slyy app that was allowed or refused and then deleted.
    var isMissing: Bool { bundleID != nil && location == nil }

    /// The name in Finder; what the app calls itself only if it is not there.
    var displayName: String {
        guard let location else { return name }
        let shown = FileManager.default.displayName(atPath: location.path)
        return shown.hasSuffix(".app") ? String(shown.dropLast(4)) : shown
    }
}

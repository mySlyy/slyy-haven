import HavenSetup
import SwiftUI

/// Pairing: paste the code, see which server it is for, connect.
struct ConnectView: View {
    /// Set when the Mac already has a server and the user may go back.
    let cancel: (() -> Void)?
    let done: () -> Void

    @EnvironmentObject private var haven: Haven
    @State var pasted = ""
    @State var problem: PairingProblem?
    @State private var isConnecting = false
    /// Moves on when the code runs out, so that the window says so by itself.
    @State private var now = Date()
    @AccessibilityFocusState private var isOnProblem: Bool

    private var code: PairingCode? { PairingCode(pasted) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Connect to your Slyy server")
                .font(.title2.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
            Text(code == nil
                ? "Ask the person who runs your Slyy server for a pairing code. Copy the whole text and paste it here. A code works once and only for a few minutes."
                : "Check that this is your server. If you are not sure, ask the person who gave you the code.")
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 8)
            Group {
                if let code { summary(code) } else { input }
            }
            .padding(.top, 20)
            if let message = problemText {
                Label { Text(message).fixedSize(horizontal: false, vertical: true) } icon: {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                }
                .accessibilityFocused($isOnProblem)
                .padding(.top, 16)
                if shownProblem == .unreachable {
                    LocalNetworkHint()
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 8)
                }
                if shownProblem?.needsServerAdmin == true {
                    // The step that helps; trying again is not a way around it.
                    Button("Copy Details") { haven.copyDetails() }.primary()
                        .padding(.top, 12)
                } else if shownProblem?.hasDetails == true {
                    Button("Copy Details") { haven.copyDetails() }
                        .buttonStyle(.link)
                        .padding(.top, 8)
                }
            }
            Spacer(minLength: 20)
            HStack(spacing: 12) {
                if isConnecting {
                    ProgressView().controlSize(.small)
                    Text("Connecting…").foregroundStyle(.secondary)
                } else if code != nil, !needsNewCode {
                    Button("Use Another Code") { pasted = "" }
                }
                Spacer()
                if let cancel {
                    Button("Cancel", action: cancel)
                        .keyboardShortcut(.cancelAction)
                }
                if needsNewCode {
                    let another = Button("Use Another Code") { pasted = "" }
                    if shownProblem?.needsServerAdmin == true { another } else { another.primary() }
                } else if problem == .untrusted {
                    Button("Try Again", action: connect)
                } else {
                    Button(problem == nil ? "Connect" : "Try Again", action: connect)
                        .primary()
                        .disabled(code == nil)
                }
            }
            .controlSize(.large)
        }
        .disabled(isConnecting)
        .padding(28)
        .onChange(of: pasted) { _ in problem = nil }
        .task(id: code?.expires) {
            guard let expires = code?.expires, expires > Date() else { return }
            try? await Task.sleep(for: .seconds(expires.timeIntervalSinceNow))
            now = Date()
        }
    }

    private var input: some View {
        VStack(alignment: .leading, spacing: 10) {
            TextField("Pairing code", text: $pasted, axis: .vertical)
                .lineLimit(3, reservesSpace: true)
                .textFieldStyle(.roundedBorder)
                .font(.body.monospaced())
                .autocorrectionDisabled()
            PasteButton(payloadType: String.self) { texts in
                Task { @MainActor in pasted = texts.first ?? "" }
            }
        }
    }

    /// Stands in for the code once it is complete, so the secret itself is no
    /// longer on the screen.
    private func summary(_ code: PairingCode) -> some View {
        GroupBox {
            VStack(spacing: 8) {
                row("Server", code.host)
                Divider()
                row("Valid until", code.expires.formatted(
                    date: Calendar.current.isDateInToday(code.expires) ? .omitted : .abbreviated, time: .shortened))
            }
            .padding(6)
        }
    }

    private func row(_ title: LocalizedStringKey, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Text(title)
            Spacer(minLength: 12)
            Text(verbatim: value).textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
    }

    private var isExpired: Bool { code.map { $0.expires <= max(now, Date()) } ?? false }

    private var needsNewCode: Bool { isExpired || problem?.needsNewCode == true }

    /// A code that runs out does not hide what is wrong with the server.
    private var shownProblem: PairingProblem? {
        isExpired && problem?.needsServerAdmin != true ? .expired : problem
    }

    private var problemText: LocalizedStringKey? {
        if let shownProblem { return shownProblem.text(host: code?.host ?? "") }
        guard code == nil, !pasted.isEmpty else { return nil }
        return (PairingCode.isForNewerHaven(pasted) ? PairingProblem.newerHaven : .notACode).text(host: "")
    }

    private func connect() {
        guard let code else { return }
        isConnecting = true
        problem = nil
        Task {
            do {
                try await haven.model.connect(with: code)
                done()
            } catch {
                problem = error as? PairingProblem ?? .other
                isOnProblem = true
            }
            isConnecting = false
        }
    }
}

private extension PairingProblem {
    /// The code is used up or was never good: trying it again cannot help.
    var needsNewCode: Bool {
        switch self {
        case .expired, .refused, .notAllowed, .notACode, .newerHaven, .wrongServer, .keychain: true
        case .unreachable, .untrusted, .other: false
        }
    }

    /// Only the person who runs the server can say what is wrong with it.
    var needsServerAdmin: Bool { self == .untrusted || self == .wrongServer }

    /// The person who runs the server can learn something from the details.
    var hasDetails: Bool {
        switch self {
        case .unreachable, .untrusted, .wrongServer, .keychain, .other: true
        case .expired, .refused, .notAllowed, .notACode, .newerHaven: false
        }
    }

    func text(host: String) -> LocalizedStringKey {
        switch self {
        case .expired:
            "This pairing code has expired. Ask for a new one."
        case .refused:
            "The server did not accept this code. A code works only once and only for a few minutes. Ask for a new one."
        case .notAllowed:
            "This code does not let Haven use the server. Ask for a pairing code for Slyy Haven."
        case .notACode:
            "This is not a complete pairing code. Copy the whole text you received and paste it again."
        case .newerHaven:
            "This code needs a newer version of Haven. Install the current version and paste the code again."
        case .unreachable:
            "Haven cannot reach \(host). Check your internet connection. If you use a VPN for work, turn it on."
        case .untrusted:
            "This Mac cannot confirm that \(host) is genuine, so Haven did not connect. Send the details to the person who runs the server."
        case .wrongServer:
            "\(host) is not the server this code was made for, so Haven did not connect. Send the details to the person who runs the server."
        case .keychain:
            "Haven could not save its key in the Keychain. Log out of your Mac, log in again and ask for a new code."
        case .other:
            "Haven could not connect. Try again. If it keeps failing, send the details to the person who runs the server."
        }
    }
}

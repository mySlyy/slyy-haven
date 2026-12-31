import Foundation
import Testing
@testable import HavenSetup

/// Against a real debug `havend`, so that its messages and its JSON cannot
/// drift away from what the app understands. `HAVEND_BIN` names the program.
@Suite(.enabled(if: ProcessInfo.processInfo.environment["HAVEND_BIN"] != nil), .serialized)
final class HavendTests {
    private let folder: URL
    private let havend: Havend
    private let daemon = Process()

    init() async throws {
        let program = URL(fileURLWithPath: try #require(ProcessInfo.processInfo.environment["HAVEND_BIN"]))
        // Short: a socket path has room for about 100 characters.
        folder = URL(fileURLWithPath: "/tmp/haven-\(UInt32.random(in: 0 ... .max))")
        try FileManager.default.createDirectory(
            at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let environment = [
            "HOME": folder.path,
            "HAVEN_SOCKET": folder.appendingPathComponent("s").path,
            "HAVEN_DATA_DIR": folder.appendingPathComponent("data").path,
            "HAVEN_TEST_KEYSTORE_DIR": folder.appendingPathComponent("keys").path,
        ]
        havend = Havend(program: program, environment: environment)
        daemon.executableURL = program
        daemon.arguments = ["serve"]
        daemon.environment = environment
        daemon.standardError = FileHandle.nullDevice
        try daemon.run()
        for _ in 0 ..< 100 where (try? await havend.run(["status"])) == nil {
            try await Task.sleep(for: .milliseconds(50))
        }
    }

    deinit {
        kill(daemon.processIdentifier, SIGKILL)
        try? FileManager.default.removeItem(at: folder)
    }

    private func problem(_ code: String) async throws -> PairingProblem {
        do {
            try await havend.run(["pair", "-"], input: code, timeout: 30)
        } catch let failure as Havend.Failure {
            return PairingProblem(failure)
        }
        throw Havend.Failure(message: "pairing succeeded")
    }

    @Test func anUnpairedMacIsUnderstood() async throws {
        let status = try HavenStatus(json: await havend.run(["status", "--json"]))
        #expect(status.link == .unpaired)
        #expect(status.host == nil)
        #expect(status.apps.isEmpty && status.requests.isEmpty)
        #expect(try await havend.run(["version"]).hasPrefix("havend \(status.version) ("))
    }

    @Test func pairingProblemsAreRecognized() async throws {
        let code = PairingCodeTests.code
        func with(_ url: String) -> String { code.replacingOccurrences(of: "wss://slyy.example.com/v1/racp/ws", with: url) }
        #expect(try await problem(code.replacingOccurrences(of: "2099", with: "2020")) == .expired)
        #expect(try await problem("hello") == .notACode)
        #expect(try await problem(code.replacingOccurrences(of: "\"slyy\":1", with: "\"slyy\":2")) == .notACode)
        #expect(try await problem(with("https://slyy.example.com")) == .notACode)
        #expect(try await problem("slyy_AQJeC-EAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICc2x5eS5leGFtcGxlLmNvbXs40Mw") == .expired)
        #expect(try await problem(String(PairingCodeTests.short.dropLast())) == .notACode)
        #expect(try await problem("slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICbm8tc3VjaC1ob3N0LmludmFsaWQrzq3a") == .unreachable)
        #expect(try await problem(with("ws://127.0.0.1:1/v1/racp/ws")) == .unreachable)
        #expect(try await problem(with("wss://no-such-host.invalid/v1/racp/ws")) == .unreachable)
    }
}

@Suite struct PairingProblemTests {
    /// Messages that need a server or a certificate to provoke; the texts are
    /// those in `link.rs`, `net.rs` and `server.rs`.
    @Test(arguments: [
        ("Slyyd refused the pairing code (HTTP 401)", PairingProblem.refused),
        ("PAIRING_FAILED: the pairing code is unknown or already used", .refused),
        ("Slyyd refused the pairing code (HTTP 429)", .other),
        ("Slyyd refused the pairing code (HTTP 503)", .other),
        ("Slyyd did not grant a controller device token", .notAllowed),
        ("Slyyd's key matches neither pin in the pairing code", .wrongServer),
        ("keystore: User interaction is not allowed.", .keychain),
        ("cannot reach Slyyd: TLS handshake with a.example failed (OSStatus -9813)", .untrusted),
        ("cannot reach Slyyd: TLS handshake with a.example failed (OSStatus -9843)", .untrusted),
        ("cannot reach Slyyd: TLS handshake with a.example failed (OSStatus -9806)", .unreachable),
        ("not running (/x: No such file)", .other),
    ])
    func eachMessageHasItsProblem(message: String, problem: PairingProblem) {
        #expect(PairingProblem(.init(message: "haven: " + message)) == problem)
    }
}

@Suite struct HavenStatusTests {
    @Test(arguments: ["", "[]", #"{"version":"1","link":{"state":"unpaired"}}"#,
                      #"{"version":"1","link":{"state":"new"},"grants":{"apps":[],"pending":[]}}"#,
                      #"{"version":"1","link":{"state":"paired"},"grants":{"apps":[{"app":"a"}],"pending":[]}}"#])
    func anIncompleteStatusIsAnError(json: String) {
        #expect(throws: Havend.Failure.self) { try HavenStatus(json: json) }
    }

    @Test func readsAppsAndRequests() throws {
        let status = try HavenStatus(json: #"""
            {"version":"0.3.0","link":{"state":"repair_needed","url":"wss://slyy.example.com:8443/v1/racp/ws","device_id":"d"},
             "grants":{"apps":[{"app":"team:T/ai.slyy.writer","name":"Writer","classes":[],"agent":false,"denied_at":1}],
             "pending":[{"request_id":"r1","app":"team:T/ai.slyy.mailr","name":"Mailr","ask":{"classes":["flash"],"agent":true}}]}}
            """#)
        #expect(status.link == .repairNeeded)
        #expect(status.host == "slyy.example.com")
        #expect(status.apps.first?.access.isEmpty == true)
        let request = try #require(status.requests.first)
        #expect(request.id == "r1")
        #expect(request.app.bundleID == "ai.slyy.mailr")
        #expect(request.app.access == .init(classes: ["flash"], agent: true))
    }

    @Test func showsTheServersNameAsItIs() throws {
        let status = try HavenStatus(json: #"""
            {"version":"0.3.0","link":{"state":"connected","url":"wss://xn--80ak6aa92e.com/v1/racp/ws"},"grants":{"apps":[],"pending":[]}}
            """#)
        #expect(status.host == "xn--80ak6aa92e.com")
    }

    @Test func anUnsignedAppHasNoBundleIdentifier() {
        let app = HavenStatus.App(key: "exe:/tmp/x", name: "x", access: .init(classes: [], agent: true))
        #expect(app.bundleID == nil)
    }
}

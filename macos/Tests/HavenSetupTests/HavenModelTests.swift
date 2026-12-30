import Foundation
import Testing
@testable import HavenSetup

@MainActor
@Suite struct HavenModelTests {
    let mac: TestMac
    init() throws { mac = try TestMac() }

    private static func running(_ link: HavenStatus.Link) -> HavenModel.Screen {
        .running(HavenStatus(version: TestMac.version, link: link, host: nil, apps: [], requests: []))
    }

    private func code() throws -> PairingCode { try #require(PairingCode(PairingCodeTests.code)) }

    @Test func aNewMacIsWelcomedAndNothingRunsUnasked() async {
        let model = mac.model()
        await model.refresh()
        #expect(model.screen == .welcome)
        #expect(mac.calls.isEmpty)
    }

    @Test func settingUpLeadsToConnecting() async throws {
        let model = mac.model()
        await model.refresh()
        await model.setUp()
        #expect(model.screen == Self.running(.unpaired))
        try await model.connect(with: code())
        #expect(model.screen == Self.running(.connected))
        #expect(mac.calls == ["install", "pair -"])
        #expect(mac.text("code") == PairingCodeTests.code)
    }

    @Test(arguments: ["0.1.0", "0.2.0"])
    func anOlderHavenIsUpdatedAndStaysConnected(version: String) async throws {
        let old = mac.home.path + "/Library/Application Support/Slyy Haven/bin/havend"
        try mac.install(program: old, version: version)
        try mac.set("link", "connected")
        let model = mac.model()
        await model.refresh()
        #expect(model.screen == Self.running(.connected))
        #expect(mac.calls == ["install"])
        await model.refresh()
        #expect(mac.calls == ["install"])
    }

    @Test func aReplacedAppRestartsTheOldDaemon() async throws {
        try mac.install(program: mac.installation.program.path, version: "0.2.9")
        let model = mac.model()
        await model.refresh()
        #expect(mac.calls == ["install"])
        #expect(model.screen == Self.running(.unpaired))
    }

    @Test func aDaemonThatStoppedIsStartedOnce() async throws {
        try mac.install(program: mac.installation.program.path, version: TestMac.version)
        try FileManager.default.removeItem(at: mac.home.appendingPathComponent("running"))
        try mac.set("fail-install", "launchctl bootstrap failed (5)")
        let model = mac.model()
        await model.refresh()
        #expect(model.screen == .setUpFailed)
        #expect(model.details == "haven: launchctl bootstrap failed (5)")
        await model.refresh()
        #expect(mac.calls == ["install"])
        try FileManager.default.removeItem(at: mac.home.appendingPathComponent("fail-install"))
        await model.setUp()
        #expect(model.screen == Self.running(.unpaired))
    }

    @Test func aDaemonThatIsBusyIsNotRestarted() async throws {
        try mac.install(program: mac.installation.program.path, version: TestMac.version)
        let model = mac.model(timeLimit: 0.5)
        try mac.set("busy", "")
        await model.refresh()
        #expect(mac.calls.isEmpty)
        #expect(model.screen == .setUpFailed)
        #expect(model.details == "havend status did not answer in time")
        try FileManager.default.removeItem(at: mac.home.appendingPathComponent("busy"))
        await model.refresh()
        #expect(model.screen == Self.running(.unpaired))
        #expect(mac.calls.isEmpty)
    }

    @Test func aDaemonOfTheWrongVersionDoesNotCauseALoop() async throws {
        try mac.set("version", "9.9.9")
        let model = mac.model()
        await model.setUp()
        #expect(model.screen == .setUpFailed)
        await model.refresh()
        await model.refresh()
        #expect(mac.calls == ["install"])
    }

    @Test func aBackgroundItemTheUserTurnedOffStaysOff() async throws {
        try mac.install(program: mac.installation.program.path, version: TestMac.version)
        try FileManager.default.removeItem(at: mac.home.appendingPathComponent("running"))
        let model = mac.model(isTurnedOff: { true })
        await model.refresh()
        #expect(model.screen == .turnedOff)
        #expect(mac.calls.isEmpty)
    }

    @Test func theAppMustBeInApplications() async throws {
        let downloads = try TestMac(folder: "Downloads")
        let model = downloads.model()
        await model.refresh()
        #expect(model.screen == .moveToApplications)
        #expect(downloads.text("calls").isEmpty)
    }

    @Test func aRefusedCodeIsExplainedAndNothingChanges() async throws {
        let model = mac.model()
        await model.setUp()
        try mac.set("fail-pair", "Slyyd refused the pairing code (HTTP 401)")
        await #expect(throws: PairingProblem.refused) { try await model.connect(with: code()) }
        #expect(model.screen == Self.running(.unpaired))
        #expect(model.details == "haven: Slyyd refused the pairing code (HTTP 401)")
    }

    @Test func helpAppearsOnlyWhenConnectingTakesLong() async throws {
        let model = mac.model(patience: 0.3)
        await model.setUp()
        try mac.set("link", "connecting")
        await model.refresh()
        #expect(!model.isStruggling)
        try await Task.sleep(for: .milliseconds(400))
        await model.refresh()
        #expect(model.isStruggling)
        try mac.set("link", "connected")
        await model.refresh()
        #expect(!model.isStruggling)
        #expect(model.screen == Self.running(.connected))
    }

    @Test func permissionsAreAnsweredAndTakenBack() async throws {
        let app = HavenStatus.App(key: "team:T/ai.slyy.mailr", name: "Mailr", access: .init(classes: ["flash"], agent: false))
        let model = mac.model()
        await model.setUp()
        try await model.answer(.init(id: "r1", app: app), allow: true)
        try await model.answer(.init(id: "r2", app: app), allow: false)
        try await model.forget(app)
        #expect(mac.calls == ["install", "grants approve r1", "grants deny r2", "grants revoke team:T/ai.slyy.mailr"])
    }

    @Test func uninstallingLeavesNothingBehind() async throws {
        let model = mac.model()
        await model.setUp()
        try await model.connect(with: code())
        #expect(try await model.uninstall())
        #expect(mac.calls == ["install", "pair -", "unpair", "uninstall"])
        #expect(!mac.exists("Library/LaunchAgents/ai.slyy.havend.plist"))
        #expect(!mac.exists("Library/Application Support/Slyy Haven"))
        #expect(!mac.exists("Library/Logs/Slyy Haven"))
        #expect(mac.exists("Library/Application Support"))
    }

    @Test func uninstallingReportsAKeyThatStayed() async throws {
        let model = mac.model()
        await model.setUp()
        try mac.set("fail-unpair", "not running")
        #expect(try await model.uninstall() == false)
        #expect(!mac.exists("Library/LaunchAgents/ai.slyy.havend.plist"))
    }

    @Test func aProgramThatHangsIsStopped() async {
        await #expect(throws: Havend.Failure(message: "havend sleep did not answer in time", timedOut: true)) {
            try await mac.havend.run(["sleep"], timeout: 0.5)
        }
    }

    @Test func aCrashIsNotReportedAsSlowness() async {
        await #expect(throws: Havend.Failure(message: "havend crash stopped unexpectedly (signal \(SIGSEGV))")) {
            try await mac.havend.run(["crash"])
        }
    }
}

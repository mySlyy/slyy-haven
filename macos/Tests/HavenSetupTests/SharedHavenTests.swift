import Foundation
import Testing
@testable import HavenSetup

/// The first Slyy app brings Haven, the last one takes it along.
@MainActor
@Suite struct SharedHavenTests {
    private static let writer = "Applications/Slyy Writer.app"
    private static let haven = "Applications/Slyy Haven.app"

    /// The Haven that Writer carries, on a Mac without another one.
    private func carried(version: String = TestMac.version) throws -> TestMac {
        let mac = try TestMac(folder: "\(Self.writer)/Contents/Helpers")
        try mac.add(app: "\(Self.writer)/Contents/Helpers/Slyy Haven.app", id: "ai.slyy.haven", version: version)
        return mac
    }

    private func version(_ mac: TestMac) -> String? {
        let info = mac.home.appendingPathComponent("\(Self.haven)/Contents/Info.plist")
        return (NSDictionary(contentsOf: info) as? [String: Any])?["CFBundleShortVersionString"] as? String
    }

    // MARK: The first app

    @Test func theFirstAppBringsHaven() async throws {
        let mac = try carried()
        let model = mac.model()
        var opened: [String] = []
        model.isGenuine = { _ in true }
        model.handOver = { opened.append($0.path) }
        await model.refresh()
        await model.refresh()
        #expect(opened == [mac.home.appendingPathComponent(Self.haven).path])
        #expect(version(mac) == TestMac.version)
        #expect(mac.calls.isEmpty)
        #expect(try FileManager.default.contentsOfDirectory(atPath: mac.home.path + "/Applications").count == 2)
    }

    @Test(arguments: [("0.2.9", "0.3.0"), ("0.3.0", "0.3.0"), ("0.3.1", "0.3.1"), ("0.10.0", "0.10.0")])
    func theNewestHavenStays(installed: String, expected: String) throws {
        let mac = try carried()
        try mac.add(app: Self.haven, id: "ai.slyy.haven", version: installed)
        _ = try mac.installation.moveIn { _ in true }
        #expect(version(mac) == expected)
    }

    @Test func aForeignHavenIsReplaced() throws {
        let mac = try carried()
        try mac.add(app: Self.haven, id: "ai.slyy.haven", version: "9.0")
        let foreign = mac.home.appendingPathComponent(Self.haven).path
        _ = try mac.installation.moveIn { $0.path != foreign }
        #expect(version(mac) == TestMac.version)
    }

    @Test func twoAppsInstallOneAfterTheOther() async throws {
        let mac = try carried()
        let other = open(mac.home.path + "/Applications", O_RDONLY)
        #expect(flock(other, LOCK_EX) == 0)
        let second = Task.detached { try mac.installation.moveIn { _ in true } }
        try await Task.sleep(nanoseconds: 300_000_000)
        #expect(!mac.exists(Self.haven))
        // The first one is done, with a newer Haven: the second leaves it alone.
        try mac.add(app: Self.haven, id: "ai.slyy.haven", version: "9.0")
        close(other)
        _ = try await second.value
        #expect(version(mac) == "9.0")
    }

    @Test func aDamagedCopyIsNotInstalled() async throws {
        let mac = try carried()
        let model = mac.model()
        await model.refresh()
        #expect(model.screen == .moveToApplications)
        #expect(!mac.exists(Self.haven))
        #expect(model.details == "the copy of Slyy Haven is damaged")
    }

    // MARK: The last app

    /// Haven set up in Applications, with Writer and Mailr next to it.
    private func inUse() async throws -> (TestMac, HavenModel) {
        let mac = try TestMac()
        try mac.add(app: Self.writer, id: "ai.slyy.writer")
        try mac.add(app: "Applications/Slyy/Slyy Mailr.app", id: "ai.slyy.mailr")
        let model = mac.model()
        await model.setUp()
        #expect(try await !model.removeIfUnused(after: 0) { _ in false })
        return (mac, model)
    }

    @Test func settingUpWatchesTheApplicationsFolders() async throws {
        let (mac, model) = try await inUse()
        await model.refresh()
        let label = "gui/\(getuid())"
        #expect(mac.text("launchctl-calls") == "bootout \(label)/ai.slyy.haven.watch\nbootstrap \(label) \(mac.installation.watchAgent.path)\n")
        let plist = NSDictionary(contentsOf: mac.installation.watchAgent) as? [String: Any]
        #expect(plist?["WatchPaths"] as? [String] == [mac.home.path + "/Applications"])
    }

    @Test func havenStaysUntilTheLastAppIsGone() async throws {
        let (mac, model) = try await inUse()
        try mac.remove(Self.writer)
        #expect(try await !model.removeIfUnused(after: 0) { _ in false })
        try mac.remove("Applications/Slyy/Slyy Mailr.app")
        #expect(try await model.removeIfUnused(after: 0) { _ in false })
        #expect(mac.calls == ["install", "unpair", "uninstall"])
        #expect(!mac.exists("Library/LaunchAgents/ai.slyy.haven.watch.plist"))
        #expect(!mac.exists("Library/LaunchAgents/ai.slyy.havend.plist"))
        #expect(!mac.exists("Library/Application Support/Slyy Haven"))
    }

    @Test func theAppIsRememberedDespiteAnOldWatch() async throws {
        let (mac, model) = try await inUse()
        _ = try await model.uninstall()
        try mac.installation.watchPlist.write(to: mac.installation.watchAgent)
        await mac.model().setUp()
        #expect(mac.installation.seenApps.contains("ai.slyy.writer"))
    }

    @Test func settingUpAgainInTheSameWindowWatchesAgain() async throws {
        let (mac, model) = try await inUse()
        _ = try await model.uninstall()
        await model.stopWatching()
        await model.setUp()
        #expect(mac.exists("Library/LaunchAgents/ai.slyy.haven.watch.plist"))
    }

    @Test func anAppThatIsBeingUpdatedComesBack() async throws {
        let (mac, model) = try await inUse()
        try mac.remove(Self.writer)
        try mac.remove("Applications/Slyy/Slyy Mailr.app")
        let check = Task { try await model.removeIfUnused(after: 1) { _ in false } }
        try await Task.sleep(nanoseconds: 300_000_000)
        try mac.add(app: Self.writer, id: "ai.slyy.writer", version: "2")
        #expect(try await !check.value)
        #expect(mac.calls == ["install"])
    }

    @Test func anAppOutsideTheApplicationsFoldersCounts() async throws {
        let (mac, model) = try await inUse()
        try mac.remove(Self.writer)
        try mac.remove("Applications/Slyy/Slyy Mailr.app")
        #expect(try await !model.removeIfUnused(after: 0) { $0 == "ai.slyy.writer" })
        #expect(mac.calls == ["install"])
    }

    @Test func aHavenInstalledOnItsOwnStays() async throws {
        let mac = try TestMac()
        try mac.add(app: "Applications/Other.app", id: "com.example.other")
        let model = mac.model()
        await model.setUp()
        #expect(try await !model.removeIfUnused(after: 0) { _ in false })
        #expect(mac.calls == ["install"])
    }
}

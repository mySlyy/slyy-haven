import Foundation

/// Where Haven is, and what an earlier version left on this Mac.
package struct Installation: Sendable {
    /// `Slyy Haven.app`.
    package let app: URL
    /// The version of this app and of the `havend` in it.
    package let version: String
    let home: URL
    /// Where apps live: for everybody on this Mac, then for this user.
    let folders: [URL]

    package init(
        app: URL, version: String, home: URL = FileManager.default.homeDirectoryForCurrentUser,
        shared: URL? = URL(fileURLWithPath: "/Applications")
    ) {
        self.app = app
        self.version = version
        self.home = home
        folders = [shared, home.appendingPathComponent("Applications")].compactMap { $0 }
    }

    package var program: URL { app.appendingPathComponent("Contents/MacOS/havend") }

    /// The launch agent `havend install` writes.
    package var agent: URL { home.appendingPathComponent("Library/LaunchAgents/ai.slyy.havend.plist") }

    /// The daemon runs from inside the app, so the app must stay where it is:
    /// not on the disk image, and not in Downloads, where macOS runs a copy.
    var isInApplications: Bool {
        if isCarried { return false }
        let folder = app.deletingLastPathComponent().standardizedFileURL.path
        return folder == "/Applications" || folder.hasPrefix("/Applications/")
            || folder == home.appendingPathComponent("Applications").standardizedFileURL.path
    }

    /// The program the agent starts; `nil` when Haven is not set up.
    var agentProgram: String? {
        (NSDictionary(contentsOf: agent)?["ProgramArguments"] as? [String])?.first
    }

    /// Settings and permissions.
    var data: URL { home.appendingPathComponent("Library/Application Support/Slyy Haven") }

    /// What `havend uninstall` leaves in place: the watch for the last app, settings, permissions and logs.
    func removeData() throws {
        for item in [watchAgent, data, home.appendingPathComponent("Library/Logs/Slyy Haven")]
        where FileManager.default.fileExists(atPath: item.path) {
            try FileManager.default.removeItem(at: item)
        }
    }
}

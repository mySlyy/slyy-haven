import Foundation

/// `havend status --json`: the running daemon, its link and who may use it.
package struct HavenStatus: Equatable, Sendable {
    package enum Link: String, Sendable {
        case unpaired, paired, connecting, connected, revoked
        case repairNeeded = "repair_needed"
    }

    /// What an app may use, or asks for.
    package struct Access: Equatable, Sendable {
        package let classes: [String]
        package let agent: Bool

        package init(classes: [String], agent: Bool) {
            self.classes = classes
            self.agent = agent
        }

        package var isEmpty: Bool { classes.isEmpty && !agent }
    }

    /// An app Haven knows. `key` is the identity Haven verified
    /// (`team:<team>/<bundle id>`); `name` is only what the app calls itself.
    package struct App: Equatable, Sendable, Identifiable {
        package let key: String
        package let name: String
        package let access: Access

        package init(key: String, name: String, access: Access) {
            self.key = key
            self.name = name
            self.access = access
        }

        package var id: String { key }

        /// The bundle identifier of a Slyy app. `havend` gives a `team:` key only to
        /// a running program whose signature it has checked against Slyy's team.
        package var bundleID: String? {
            guard key.hasPrefix("team:"), let slash = key.firstIndex(of: "/") else { return nil }
            return String(key[key.index(after: slash)...])
        }
    }

    package struct Request: Equatable, Sendable, Identifiable {
        package let id: String
        package let app: App
    }

    package let version: String
    package let link: Link
    /// The server this Mac is connected to, without port and path.
    package let host: String?
    package let apps: [App]
    package let requests: [Request]
}

extension HavenStatus {
    package init(json: String) throws {
        struct Reply: Decodable {
            struct Link: Decodable { let state: String; let url: String? }
            struct Ask: Decodable { let classes: [String]?; let agent: Bool? }
            struct Entry: Decodable {
                let request_id: String?
                let app: String
                let name: String
                let classes: [String]?
                let agent: Bool?
                let ask: Ask?
            }
            struct Grants: Decodable { let apps: [Entry]; let pending: [Entry] }
            let version: String
            let link: Link
            let grants: Grants
        }
        let reply = try JSONDecoder().decode(Reply.self, from: Data(json.utf8))
        guard let link = Link(rawValue: reply.link.state) else {
            throw Havend.Failure(message: "unknown link state \(reply.link.state)")
        }
        self.version = reply.version
        self.link = link
        host = reply.link.url.flatMap { URLComponents(string: $0)?.encodedHost }
        apps = reply.grants.apps.map {
            App(key: $0.app, name: $0.name, access: Access(classes: $0.classes ?? [], agent: $0.agent ?? false))
        }
        requests = reply.grants.pending.compactMap {
            guard let id = $0.request_id else { return nil }
            let ask = Access(classes: $0.ask?.classes ?? [], agent: $0.ask?.agent ?? false)
            return Request(id: id, app: App(key: $0.app, name: $0.name, access: ask))
        }
    }
}

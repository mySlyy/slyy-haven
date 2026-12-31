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
        let reply = JSONObject(json)
        let link = reply?["link"] as? JSONObject, grants = reply?["grants"] as? JSONObject
        guard let version = reply?["version"] as? String, let state = link?["state"] as? String,
              let apps = grants?["apps"] as? [JSONObject], let pending = grants?["pending"] as? [JSONObject]
        else { throw Havend.Failure(message: "unknown answer from havend") }
        guard let known = Link(rawValue: state) else { throw Havend.Failure(message: "unknown link state \(state)") }
        self.version = version
        self.link = known
        host = (link?["url"] as? String).flatMap { URLComponents(string: $0)?.encodedHost }
        self.apps = try apps.map { try App($0, access: $0) }
        requests = try pending.compactMap {
            guard let id = $0["request_id"] as? String else { return nil }
            return Request(id: id, app: try App($0, access: $0["ask"] as? JSONObject))
        }
    }
}

private extension HavenStatus.App {
    init(_ entry: JSONObject, access: JSONObject?) throws {
        guard let key = entry["app"] as? String, let name = entry["name"] as? String
        else { throw Havend.Failure(message: "unknown answer from havend") }
        self.init(key: key, name: name, access: HavenStatus.Access(
            classes: access?["classes"] as? [String] ?? [], agent: access?["agent"] as? Bool ?? false))
    }
}

typealias JSONObject = [String: Any]

extension JSONObject {
    init?(_ json: String) {
        guard let object = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? JSONObject else { return nil }
        self = object
    }
}

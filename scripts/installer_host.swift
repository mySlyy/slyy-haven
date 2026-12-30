// A sandboxed app that carries Haven, for scripts/installer_check.py. It does what
// a Slyy app does when it starts (docs/desktop_apps.md), then says what came of it:
// the state, whether this is a sandbox, and the version of the Haven that answers.
import Foundation
import XPC

let service = xpc_connection_create("ai.slyy.haven.installer", nil)
xpc_connection_set_event_handler(service) { _ in }
xpc_connection_resume(service)
let answer = xpc_connection_send_message_with_reply_sync(service, xpc_dictionary_create(nil, nil, 0))
let state = xpc_dictionary_get_string(answer, "state").map { String(cString: $0) } ?? "none"

func havenVersion(team: String) -> String {
    let home = String(cString: getpwuid(getuid()).pointee.pw_dir)
    let path = "\(home)/Library/Group Containers/\(team).ai.slyy/haven.sock"
    var address = sockaddr_un()
    address.sun_family = sa_family_t(AF_UNIX)
    withUnsafeMutableBytes(of: &address.sun_path) { $0.copyBytes(from: path.utf8.prefix($0.count - 1)) }
    let haven = socket(AF_UNIX, SOCK_STREAM, 0)
    let connected = withUnsafePointer(to: &address) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            connect(haven, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
        }
    }
    guard connected == 0 else { return "errno-\(errno)" }
    let hello = #"{"jsonrpc":"2.0","id":1,"method":"haven/initialize","params":{"protocol":"haven.v1"}}"# + "\n"
    _ = hello.withCString { write(haven, $0, strlen($0)) }
    var buffer = [UInt8](repeating: 0, count: 65536)
    let count = read(haven, &buffer, 65536)
    let reply = try? JSONSerialization.jsonObject(with: Data(buffer.prefix(max(count, 0)))) as? [String: Any]
    let server = (reply?["result"] as? [String: Any])?["server"] as? [String: Any]
    return server?["version"] as? String ?? "refused"
}

let sandboxed = NSHomeDirectory().contains("/Library/Containers/")
print(state, sandboxed ? "sandboxed" : "free", havenVersion(team: CommandLine.arguments[1]))

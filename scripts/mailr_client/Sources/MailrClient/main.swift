// Mailr's own assistant code without its window, for scripts/journey_check.py.
// Reads "ask <question>" and "stop <question>" from standard input, one line
// each, and prints what Mailr would show. "stop" stops at the first answer text.
// usage: MailrClient <Team ID>
import Foundation
import SlyyMailKit

struct Mailbox: MailboxAccess {
    func searchAll(_ query: String, limit: Int) async throws -> [MessageSummary] {
        [MessageSummary(uid: 1, folder: "INBOX", date: Date(timeIntervalSince1970: 0), subject: "Offer")]
    }

    func plainText(of message: MessageSummary) async throws -> String { "The offer is valid until May." }
}

func say(_ line: String) {
    FileHandle.standardOutput.write(Data((line.replacingOccurrences(of: "\n", with: " ") + "\n").utf8))
}

guard let path = HavenClient.defaultSocketPath(teamID: CommandLine.arguments.dropFirst().first) else {
    fatalError("no place for Haven's socket")
}
let client = try await HavenClient.connect(path: path, app: "Slyy Mailr", version: "check")
await client.onStatus { say("status \($0)") }
let assistant = MailAssistant(client: client, mailbox: Mailbox())

while let line = readLine() {
    let words = line.split(separator: " ", maxSplits: 1).map(String.init)
    guard words.count == 2 else { continue }
    do {
        let context = AssistantContext.mailbox(question: words[1], me: "me@example.com")
        events: for try await event in assistant.run(words[1], context: context) {
            switch event {
            case .text(let text):
                say("text \(text)")
                if words[0] == "stop" { break events }
            case .step(let step): say("step \(step)")
            case .proposal(.draft(let draft)): say("draft \(draft.body)")
            case .done: say("done")
            default: break
            }
        }
        if words[0] == "stop" { say("stopped") }
    } catch {
        say("error \(error)")
    }
}

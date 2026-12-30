import Foundation
import Testing
@testable import HavenSetup

@Suite struct PairingCodeTests {
    static let code = #"{"slyy":1,"url":"wss://slyy.example.com/v1/racp/ws","token":"ppt1.abcdefghijklmnop","exp":"2099-01-01T00:00:00.000Z"}"#

    @Test func showsTheServerAndTheTimeLimit() throws {
        let code = try #require(PairingCode(Self.code))
        #expect(code.host == "slyy.example.com")
        #expect(code.expires == Date(timeIntervalSince1970: 4_070_908_800))
        #expect(code.text == Self.code)
        let plain = Self.code.replacingOccurrences(of: ".000Z", with: "Z")
        #expect(PairingCode(plain)?.expires == code.expires)
    }

    @Test(arguments: [
        "Your code:\n\n\(code)\n\nIt is valid for 10 minutes.",
        "`\(code)`",
        code.replacingOccurrences(of: ",", with: ",\r\n  "),
        code.replacingOccurrences(of: "racp", with: "ra\ncp"),
        code.replacingOccurrences(of: "\"", with: "\u{201D}"),
    ])
    func readsACodeCopiedFromAMessage(pasted: String) {
        #expect(PairingCode(pasted)?.text == Self.code)
    }

    @Test(arguments: [
        "", "hello", "{}", "}{",
        code.replacingOccurrences(of: "\"slyy\":1", with: "\"slyy\":2"),
        code.replacingOccurrences(of: "wss://slyy.example.com/v1/racp/ws", with: ""),
        code.replacingOccurrences(of: "2099-01-01T00:00:00.000Z", with: "tomorrow"),
        String(code.dropLast(20)),
        code + String(repeating: " ", count: 9000),
    ])
    func rejectsEverythingElse(pasted: String) {
        #expect(PairingCode(pasted) == nil)
    }
}

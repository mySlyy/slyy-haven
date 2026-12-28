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
        "> " + code.replacingOccurrences(of: ",", with: ",\n> "),
        "\u{FEFF}" + code.replacingOccurrences(of: "/", with: "/\u{200B}"),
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

    /// The same strings as in `haven-core/src/link.rs`: from a server with a
    /// next key, without one, on another port, and of a later version.
    static let short = "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICc2x5eS5leGFtcGxlLmNvbX7brmM"
    static let onePin = "slyy_AQHypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAXNseXkuZXhhbXBsZS5jb21pgSBn"
    static let port = "slyy_AQLypSOA----____ABD7777___8AEPvvvv___wAQ----____ABABAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICZGFydC5leGFtcGxlLmNvbTo4NDQznU7iEQ"
    static let version2 = "slyy_AgLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICc2x5eS5leGFtcGxlLmNvbShAalA"

    @Test func readsAShortCode() throws {
        let code = try #require(PairingCode(Self.short))
        #expect(code.host == "slyy.example.com")
        #expect(code.expires == Date(timeIntervalSince1970: 4_070_908_800))
        #expect(code.text == Self.short)
        #expect(PairingCode(Self.onePin)?.host == "slyy.example.com")
    }

    /// What the user confirms is where Haven connects.
    @Test func showsAnUnusualPort() {
        #expect(PairingCode(Self.port)?.host == "dart.example.com:8443")
        func json(_ port: String) -> String {
            Self.code.replacingOccurrences(of: "example.com", with: "example.com" + port)
        }
        #expect(PairingCode(json(":8443"))?.host == "slyy.example.com:8443")
        #expect(PairingCode(json(":443"))?.host == "slyy.example.com")
    }

    /// In its own letters this name looks like "apple.com".
    @Test(arguments: [
        "slyy_AQHypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAXhuLS04MGFrNmFhOTJlLmNvbR6dzpw",
        code.replacingOccurrences(of: "slyy.example.com", with: "xn--80ak6aa92e.com"),
    ])
    func doesNotShowALookalikeName(pasted: String) {
        #expect(PairingCode(pasted)?.host == "xn--80ak6aa92e.com")
    }

    static let middle = short.index(short.startIndex, offsetBy: 76)

    @Test(arguments: [
        "Your code:\n\n\(short)\n\nIt is valid for 10 minutes.",
        "The code is \(short).",
        "`\(short)`", "<\(short)>", "\u{201E}\(short)\u{201C}",
        "Codes start with slyy_ and look like this: \(short) Bye",
        short[..<middle] + "\r\n" + short[middle...],
        "  \(short[..<middle]) \n\t\(short[middle...])  \nBye",
        "> \(short[..<middle])\n> \(short[middle...])\n> Bye",
        ">> \(short[..<middle])\r\n>>\(short[middle...])",
        "\u{FEFF}\(short[..<middle])\u{200B}\(short[middle...])\u{2060}",
        "\(short[..<middle])\u{AD}\(short[middle...])\u{200D}",
        "\(short[..<middle])\u{A0}\n\(short[middle...])",
    ])
    func readsAShortCodeCopiedFromAMessage(pasted: String) {
        #expect(PairingCode(pasted)?.text == Self.short)
    }

    /// Some programs make one long dash out of two hyphens.
    @Test(arguments: ["\u{2013}", "\u{2014}"])
    func readsAShortCodeWithLongDashes(dash: String) {
        #expect(PairingCode(Self.port.replacingOccurrences(of: "--", with: dash))?.text == Self.port)
    }

    @Test(arguments: [
        "slyy_", String(short.dropLast()), String(short.dropFirst()), String(short.dropLast(60)),
        short.replacingOccurrences(of: "BAQE", with: "BAQF"),
        "\(short[..<middle]) and \(short[middle...])",
        String(repeating: "slyy_ ", count: 1300),
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICQS5leGFtcGxl_pTCMA",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICEyXpNw",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICYS5leGFtcGxlL3ghqzew",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICdXNlckBhLmV4YW1wbGU0ufe6",
        "slyy_AQLypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICw6QuZXhhbXBsZS0sfiE",
        "slyy_AQDypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh9zbHl5LmV4YW1wbGUuY29teN95dw",
        "slyy_AQPypSOAAAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQFzbHl5LmV4YW1wbGUuY29tqXgiww"
    ])
    func rejectsADamagedShortCode(pasted: String) {
        #expect(PairingCode(pasted) == nil)
        #expect(!PairingCode.isForNewerHaven(pasted))
    }

    @Test func tellsALaterVersionFromADamagedCode() {
        #expect(PairingCode(Self.version2) == nil)
        #expect(PairingCode.isForNewerHaven("Your code: \(Self.version2)"))
        #expect(!PairingCode.isForNewerHaven(String(Self.version2.dropLast())))
        #expect(!PairingCode.isForNewerHaven(Self.short))
        #expect(!PairingCode.isForNewerHaven(Self.code))
    }
}

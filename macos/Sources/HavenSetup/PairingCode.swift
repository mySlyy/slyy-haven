import Foundation

/// A pairing code as the user pasted it, read only to show the server and the
/// time limit before anything is sent. `havend` checks it again in full.
package struct PairingCode: Equatable, Sendable {
    /// The code without what mail and chat programs add to it.
    package let text: String
    /// With the port, unless it is the usual one.
    package let host: String
    package let expires: Date

    /// Both forms: `slyy_…`, and the JSON object that is also the QR code.
    package init?(_ pasted: String) {
        guard pasted.utf8.count <= 8192 else { return nil }
        if let (text, body) = Self.short(in: pasted) {
            self.init(short: text, body)
        } else {
            self.init(json: pasted)
        }
    }

    /// Complete, but of a version that this Haven cannot read.
    package static func isForNewerHaven(_ pasted: String) -> Bool {
        guard pasted.utf8.count <= 8192, let (_, body) = short(in: pasted) else { return false }
        return body.first != 1
    }

    private init?(json pasted: String) {
        let pasted = Self.clean(pasted)
        guard let start = pasted.firstIndex(of: "{"), let end = pasted.lastIndex(of: "}"), start < end
        else { return nil }
        // No value in a code contains white space, so line breaks inside it
        // come from the mail it was copied from. The same goes for curly quotes.
        let text = String(pasted[start...end].compactMap { character -> Character? in
            if character.isWhitespace { return nil }
            return "\u{201C}\u{201D}\u{201E}\u{201F}".contains(character) ? "\"" : character
        })
        struct Payload: Decodable { let slyy: Int; let url: String; let token: String; let exp: String }
        guard let payload = try? JSONDecoder().decode(Payload.self, from: Data(text.utf8)), payload.slyy == 1,
              let host = Self.host(payload.url),
              let expires = Self.date(payload.exp)
        else { return nil }
        self.text = text
        self.host = host
        self.expires = expires
    }

    /// The layout is in `haven-core/src/link.rs`: version, number of pins, expiry
    /// (4 bytes), token and pins (32 bytes each), host.
    private init?(short text: String, _ body: [UInt8]) {
        guard body.count > 38, body[0] == 1, (1...2).contains(body[1]) else { return nil }
        let server = body.dropFirst(38 + 32 * Int(body[1]))
        let allowed = Set("abcdefghijklmnopqrstuvwxyz0123456789-.:[]".utf8)
        guard !server.isEmpty, server.allSatisfy(allowed.contains),
              let host = Self.host("wss://" + String(decoding: server, as: UTF8.self))
        else { return nil }
        self.text = text
        self.host = host
        expires = Date(timeIntervalSince1970: TimeInterval(body[2..<6].reduce(0) { $0 << 8 | UInt32($1) }))
    }

    /// The text without invisible characters and without the marks of a quoted
    /// mail. None of them is part of a code.
    private static func clean(_ pasted: String) -> String {
        var clean = String.UnicodeScalarView()
        for scalar in pasted.unicodeScalars where !scalar.properties.isDefaultIgnorableCodePoint {
            clean.append(scalar == ">" ? " " : scalar)
        }
        return String(clean)
    }

    /// The first complete short code in the text, and its bytes without the
    /// checksum. White space inside it comes from the mail it was copied from.
    private static func short(in pasted: String) -> (text: String, body: [UInt8])? {
        let prefix = "slyy_"
        // Some programs make one long dash out of two hyphens.
        var rest = clean(pasted).replacingOccurrences(of: "[\u{2013}\u{2014}]", with: "--", options: .regularExpression)[...]
        while let found = rest.range(of: prefix) {
            rest = rest[found.upperBound...]
            var code = ""
            // Room for the longest host name and for the line breaks.
            for part in rest.prefix(1024).split(whereSeparator: \.isWhitespace) {
                // The next code starts here.
                if !code.isEmpty, part.contains(prefix) { break }
                let run = part.prefix { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }
                code += run
                if code.utf8.count > 512 { break }
                if let body = checked(code) { return (prefix + code, body) }
                if run.endIndex != part.endIndex { break }
            }
        }
        return nil
    }

    private static func checked(_ code: String) -> [UInt8]? {
        let base64 = code.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        let padding = String(repeating: "=", count: (4 - base64.utf8.count % 4) % 4)
        guard let data = Data(base64Encoded: base64 + padding), data.count > 4 else { return nil }
        let bytes = [UInt8](data)
        let sum = bytes.suffix(4).reduce(0) { $0 << 8 | UInt32($1) }
        return crc32(bytes.dropLast(4)) == sum ? Array(bytes.dropLast(4)) : nil
    }

    /// CRC-32 as in zip and PNG.
    private static func crc32(_ bytes: ArraySlice<UInt8>) -> UInt32 {
        ~bytes.reduce(~0) { crc, byte in
            (0..<8).reduce(crc ^ UInt32(byte)) { value, _ in value >> 1 ^ (value & 1 == 0 ? 0 : 0xEDB8_8320) }
        }
    }

    /// As Haven connects to it: `host` would show `xn--…` names in letters that
    /// can look like those of another name.
    private static func host(_ url: String) -> String? {
        guard let parts = URLComponents(string: url), let host = parts.encodedHost, !host.isEmpty else { return nil }
        guard let port = parts.port, port != 443 else { return host }
        return "\(host):\(port)"
    }

    private static func date(_ text: String) -> Date? {
        let format = ISO8601DateFormatter()
        if let date = format.date(from: text) { return date }
        format.formatOptions.insert(.withFractionalSeconds)
        return format.date(from: text)
    }
}

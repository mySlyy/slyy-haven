import Foundation

/// A pairing code as the user pasted it, read only to show the server and the
/// time limit before anything is sent. `havend` checks it again in full.
package struct PairingCode: Equatable, Sendable {
    /// The code without what mail and chat programs add to it.
    package let text: String
    package let host: String
    package let expires: Date

    package init?(_ pasted: String) {
        guard pasted.utf8.count <= 8192, let start = pasted.firstIndex(of: "{"), let end = pasted.lastIndex(of: "}"),
              start < end
        else { return nil }
        // No value in a code contains white space, so line breaks inside it
        // come from the mail it was copied from. The same goes for curly quotes.
        let text = String(pasted[start...end].compactMap { character -> Character? in
            if character.isWhitespace { return nil }
            return "\u{201C}\u{201D}\u{201E}\u{201F}".contains(character) ? "\"" : character
        })
        struct Payload: Decodable { let slyy: Int; let url: String; let token: String; let exp: String }
        guard let payload = try? JSONDecoder().decode(Payload.self, from: Data(text.utf8)), payload.slyy == 1,
              let host = URLComponents(string: payload.url)?.host, !host.isEmpty,
              let expires = Self.date(payload.exp)
        else { return nil }
        self.text = text
        self.host = host
        self.expires = expires
    }

    private static func date(_ text: String) -> Date? {
        let format = ISO8601DateFormatter()
        if let date = format.date(from: text) { return date }
        format.formatOptions.insert(.withFractionalSeconds)
        return format.date(from: text)
    }
}

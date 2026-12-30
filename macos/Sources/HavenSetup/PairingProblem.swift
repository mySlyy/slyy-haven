import Foundation

/// Why connecting to the server failed, as far as the user can act on it.
package enum PairingProblem: Error, Equatable, Sendable {
    case expired
    /// Used before, expired, or never issued by this server.
    case refused
    /// The code does not allow what Haven needs.
    case notAllowed
    case notACode
    /// A complete code of a version that this Haven cannot read.
    case newerHaven
    case unreachable
    /// macOS does not trust the server's certificate.
    case untrusted
    /// The server is not the one the code was made for.
    case wrongServer
    case keychain
    case other

    /// From the message of the `havend` in this app; the tests run against it.
    package init(_ failure: Havend.Failure) {
        let message = failure.message
        func has(_ text: String) -> Bool { message.contains(text) }
        self = if has("pairing code expired") {
            .expired
        } else if has("refused the pairing code (HTTP 401)") || has("PAIRING_FAILED") {
            .refused
        } else if has("refused the pairing code") {
            // Too many devices or attempts at the moment: the code is still good.
            .other
        } else if has("did not grant a controller") {
            .notAllowed
        } else if has("matches neither pin") {
            .wrongServer
        } else if has("keystore:") {
            .keychain
        } else if Self.certificateErrors.contains(where: { has("OSStatus \($0))") }) {
            .untrusted
        } else if has("cannot reach Slyyd") {
            .unreachable
        } else if has("pairing code") || has("pairing URL") {
            .notACode
        } else {
            .other
        }
    }

    /// Secure Transport's verdicts on a certificate: invalid chain, bad
    /// certificate, unknown or missing root, expired, not yet valid, wrong host.
    private static let certificateErrors = [-9807, -9808, -9812, -9813, -9814, -9815, -9843]
}

import Foundation

/// The `havend` program inside the app.
///
/// Only Haven's own signed binary may pair, approve and revoke, so the app
/// does all of that by running it and never opens Haven's socket itself.
package struct Havend: Sendable {
    package struct Failure: Error, Equatable {
        /// What `havend` said, for support; the app shows its own wording.
        package let message: String
        let timedOut: Bool

        package init(message: String, timedOut: Bool = false) {
            self.message = message
            self.timedOut = timedOut
        }
    }

    let program: URL
    let environment: [String: String]?
    let timeLimit: TimeInterval

    package init(program: URL, environment: [String: String]? = nil, timeLimit: TimeInterval = 15) {
        self.program = program
        self.environment = environment
        self.timeLimit = timeLimit
    }

    /// Runs `havend <arguments>` with `input` on its standard input and
    /// returns what it printed.
    @discardableResult
    package func run(_ arguments: [String], input: String = "", timeout: TimeInterval? = nil) async throws -> String {
        try await withCheckedThrowingContinuation { done in
            DispatchQueue.global(qos: .userInitiated).async {
                done.resume(with: Result { try runAndWait(arguments, input: input, timeout: timeout ?? timeLimit) })
            }
        }
    }

    private func runAndWait(_ arguments: [String], input: String, timeout: TimeInterval) throws -> String {
        let process = Process()
        process.executableURL = program
        process.arguments = arguments
        if let environment { process.environment = environment }
        let (stdin, stdout, stderr) = (Pipe(), Pipe(), Pipe())
        process.standardInput = stdin
        process.standardOutput = stdout
        process.standardError = stderr
        // Written before the start: a few hundred bytes fit the pipe, and
        // nobody can have closed the other end yet.
        try stdin.fileHandleForWriting.write(contentsOf: Data(input.utf8))
        try stdin.fileHandleForWriting.close()
        do {
            try process.run()
        } catch {
            throw Failure(message: error.localizedDescription)
        }
        // SIGKILL: a child can inherit a blocked SIGTERM, and havend's commands
        // have nothing to clean up.
        let timer = DispatchWorkItem { if process.isRunning { kill(process.processIdentifier, SIGKILL) } }
        let deadline = DispatchTime.now() + timeout
        DispatchQueue.global().asyncAfter(deadline: deadline, execute: timer)
        // `havend` prints its result or one line of error, never both at length.
        let output = stdout.fileHandleForReading.readDataToEndOfFile()
        let error = stderr.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        timer.cancel()
        guard process.terminationReason == .exit else {
            let timedOut = DispatchTime.now() >= deadline
            let end = timedOut ? "did not answer in time" : "stopped unexpectedly (signal \(process.terminationStatus))"
            throw Failure(message: "havend \(arguments.first ?? "") \(end)", timedOut: timedOut)
        }
        guard process.terminationStatus == 0 else {
            let line = String(decoding: error, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            throw Failure(message: line)
        }
        return String(decoding: output, as: UTF8.self)
    }
}

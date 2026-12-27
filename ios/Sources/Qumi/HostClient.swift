import Foundation

/// Talks to a Qumi host server (`qq serve` on Linux / Android / desktop).
///
/// REAL CONTRACT (verified against qq/src/serve.rs, 2026-12-26):
///   POST {host}/api/say/stream  {"text":"…"}
///     -> NDJSON lines {"type":"think"|"token","text":"…"} then
///        {"type":"done","reply":"…","think":"…",…}
///   GET  {host}/api/stats       -> brain statistics JSON
///   GET  {host}/api/sessions    -> {"current":…,"sessions":[{id,preview,lines}]}
///   GET  {host}/api/qbits       -> {"enabled":bool,"qbits":[{name,chunks,…}]}
/// Auth: `X-Qq-Token` header when the host has a token (LAN mode). The
/// token lives in the Keychain (see Keychain.swift), never in defaults
/// or URLs. This client never invents a reply for her: failures are
/// honest errors in the UI.
@MainActor
final class HostClient: ObservableObject {
    @Published var isSending = false
    @Published var lastError: String?

    enum StreamEvent: Equatable {
        case think(String)
        case token(String)
        case done(reply: String)
        case error(String)
    }

    private struct SayRequest: Encodable { let text: String }
    private struct StreamLine: Decodable {
        let type: String?
        let text: String?
        let reply: String?
        let error: String?
    }

    /// Pure NDJSON line parser (unit-tested offline).
    nonisolated static func parseStreamLine(_ line: String) -> StreamEvent? {
        let trimmed = line.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              let data = trimmed.data(using: .utf8),
              let decoded = try? JSONDecoder().decode(StreamLine.self, from: data)
        else { return nil }
        if let error = decoded.error { return .error(error) }
        switch decoded.type {
        case "think": return .think(decoded.text ?? "")
        case "token": return .token(decoded.text ?? "")
        case "done": return .done(reply: decoded.reply ?? "")
        default: return nil
        }
    }

    func baseURL(from hostURLString: String) -> URL? {
        let trimmed = hostURLString.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let base = URL(string: trimmed),
              base.scheme == "http" || base.scheme == "https",
              base.host != nil else { return nil }
        return base
    }

    private func request(_ base: URL, _ path: String, method: String = "GET",
                         body: Data? = nil) -> URLRequest {
        var req = URLRequest(url: base.appendingPathComponent(path))
        req.httpMethod = method
        req.timeoutInterval = 60
        if let body {
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        if let token = Keychain.read(account: "qq-host-token"), !token.isEmpty {
            req.setValue(token, forHTTPHeaderField: "X-Qq-Token")
        }
        return req
    }

    /// Stream one chat exchange; `onEvent` fires per think/token line as
    /// it arrives. Returns her final reply, or nil with `lastError` set.
    func sendStreaming(
        _ message: String,
        hostURLString: String,
        onEvent: @escaping (StreamEvent) -> Void
    ) async -> String? {
        lastError = nil
        guard let base = baseURL(from: hostURLString) else {
            lastError = "No host server set. Add the address of the device hosting Qumi (this app cannot host her itself — see README)."
            return nil
        }
        isSending = true
        defer { isSending = false }
        do {
            let body = try JSONEncoder().encode(SayRequest(text: message))
            let req = request(base, "api/say/stream", method: "POST", body: body)
            let (bytes, response) = try await URLSession.shared.bytes(for: req)
            guard let http = response as? HTTPURLResponse else {
                lastError = "Host sent a non-HTTP response."
                return nil
            }
            guard (200..<300).contains(http.statusCode) else {
                lastError = http.statusCode == 401
                    ? "Host needs its access token (host token field). qq prints it when serving on LAN."
                    : "Host answered \(http.statusCode). Is qq's server running there?"
                return nil
            }
            var reply: String?
            for try await line in bytes.lines {
                if let event = Self.parseStreamLine(line) {
                    onEvent(event)
                    switch event {
                    case .done(let final): reply = final
                    case .error(let message): lastError = message
                    default: break
                    }
                }
            }
            if reply == nil && lastError == nil {
                lastError = "Host stream ended without her reply."
            }
            return reply
        } catch {
            lastError = "Could not reach the host: \(error.localizedDescription)"
            return nil
        }
    }

    /// Non-streaming convenience (collects the stream).
    func send(_ message: String, hostURLString: String) async -> String? {
        await sendStreaming(message, hostURLString: hostURLString) { _ in }
    }

    private func getJSON<T: Decodable>(_ type: T.Type, _ path: String,
                                       hostURLString: String) async -> T? {
        guard let base = baseURL(from: hostURLString) else {
            lastError = "No host server set."
            return nil
        }
        do {
            let (data, response) = try await URLSession.shared.data(
                for: request(base, path))
            guard let http = response as? HTTPURLResponse,
                  (200..<300).contains(http.statusCode) else {
                lastError = "Host answered an error for \(path)."
                return nil
            }
            return try JSONDecoder().decode(T.self, from: data)
        } catch {
            lastError = "Could not reach the host: \(error.localizedDescription)"
            return nil
        }
    }

    func fetchSessions(hostURLString: String) async -> [ChatSession] {
        struct Payload: Decodable {
            let current: String?
            let sessions: [ChatSession]
        }
        return await getJSON(Payload.self, "api/sessions",
                             hostURLString: hostURLString)?.sessions ?? []
    }

    func fetchQBits(hostURLString: String) async -> (enabled: Bool, qbits: [QBit]) {
        struct Payload: Decodable {
            let enabled: Bool
            let qbits: [QBit]
        }
        let payload = await getJSON(Payload.self, "api/qbits",
                                    hostURLString: hostURLString)
        return (payload?.enabled ?? false, payload?.qbits ?? [])
    }

    func fetchStats(hostURLString: String) async -> HostStats? {
        await getJSON(HostStats.self, "api/stats", hostURLString: hostURLString)
    }
}

/// Subset of qq's /api/stats we display (extra fields ignored).
struct HostStats: Decodable, Equatable {
    let chunks: Int?
    let associations: Int?
    let exchanges: Int?
    let mood: Double?
    let curiosity: Double?
    let sleeping: Bool?
    let stage: String?
}

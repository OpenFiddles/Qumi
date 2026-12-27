import Foundation

/// WebTek (OpenFiddles account) API client — same contract as the
/// dashboard's webtek.rs. No WebTek server exists yet (docs/WEBTEK.md:
/// deliberately last); this is the real client half with an injectable
/// transport so tests run offline against a mock. Local-first Qumi
/// works fully without an account.
///
/// Contract: GET /api/me, GET /api/devices,
/// POST /api/devices/register, GET /api/sync/manifest,
/// POST /api/sync/plan, POST /api/sync/merge {"confirm":true,…}.
/// Auth: Bearer token from the Keychain. Base URL must be https
/// (http only for localhost dev).
protocol WebTekTransport {
    func call(method: String, path: String, body: Data?) async throws -> (Int, Data)
}

struct URLSessionWebTekTransport: WebTekTransport {
    let baseURL: URL
    let token: String

    init?(baseURLString: String, token: String) {
        let trimmed = baseURLString.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let url = URL(string: trimmed), let host = url.host else { return nil }
        let localhost = ["127.0.0.1", "localhost", "::1"].contains(host)
        guard url.scheme == "https" || (url.scheme == "http" && localhost) else { return nil }
        guard !token.isEmpty else { return nil }
        baseURL = url
        self.token = token
    }

    func call(method: String, path: String, body: Data?) async throws -> (Int, Data) {
        var req = URLRequest(url: baseURL.appendingPathComponent(path))
        req.httpMethod = method
        req.httpBody = body
        req.timeoutInterval = 60
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let (data, response) = try await URLSession.shared.data(for: req)
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        return (status, data)
    }
}

/// Offline mock for tests: route table + recorded calls.
final class MockWebTekTransport: WebTekTransport {
    var routes: [String: (Int, Data)] = [:]
    private(set) var calls: [String] = []

    func call(method: String, path: String, body: Data?) async throws -> (Int, Data) {
        calls.append("\(method) \(path)")
        guard let hit = routes["\(method) \(path)"] else {
            throw NSError(domain: "MockWebTek", code: 404,
                          userInfo: [NSLocalizedDescriptionKey: "no mock route \(method) \(path)"])
        }
        return hit
    }
}

struct ManifestEntry: Codable, Equatable, Hashable {
    let path: String
    let sha256: String
    let bytes: Int
}

struct MergePlan: Equatable {
    var onlyLocal: [String] = []
    var onlyRemote: [String] = []
    var identical: [String] = []
    /// Same path, different hash: keep BOTH, user/Qumi decides.
    var conflicts: [String] = []
}

/// Pure diff (unit-tested): never last-writer-wins by stealth.
func diffManifests(local: [ManifestEntry], remote: [ManifestEntry]) -> MergePlan {
    let l = Dictionary(local.map { ($0.path, $0.sha256) }, uniquingKeysWith: { first, _ in first })
    let r = Dictionary(remote.map { ($0.path, $0.sha256) }, uniquingKeysWith: { first, _ in first })
    var plan = MergePlan()
    for (path, hash) in l {
        switch r[path] {
        case .none: plan.onlyLocal.append(path)
        case .some(let remoteHash) where remoteHash == hash: plan.identical.append(path)
        case .some: plan.conflicts.append(path)
        }
    }
    for path in r.keys where l[path] == nil {
        plan.onlyRemote.append(path)
    }
    plan.onlyLocal.sort(); plan.onlyRemote.sort()
    plan.identical.sort(); plan.conflicts.sort()
    return plan
}

struct WebTekClient {
    let transport: WebTekTransport

    private func ok(_ result: (Int, Data)) throws -> Data {
        guard (200..<300).contains(result.0) else {
            let text = String(data: result.1, encoding: .utf8) ?? ""
            throw NSError(domain: "WebTek", code: result.0,
                          userInfo: [NSLocalizedDescriptionKey:
                                        "WebTek answered \(result.0): \(text.prefix(200))"])
        }
        return result.1
    }

    func me() async throws -> Data {
        try ok(await transport.call(method: "GET", path: "api/me", body: nil))
    }

    func devices() async throws -> Data {
        try ok(await transport.call(method: "GET", path: "api/devices", body: nil))
    }

    func registerDevice(name: String, kind: String) async throws -> Data {
        let body = try JSONSerialization.data(
            withJSONObject: ["name": name, "kind": kind])
        return try ok(await transport.call(
            method: "POST", path: "api/devices/register", body: body))
    }

    func syncPlan(local: [ManifestEntry]) async throws -> Data {
        struct Payload: Encodable { let files: [ManifestEntry] }
        let body = try JSONEncoder().encode(Payload(files: local))
        return try ok(await transport.call(
            method: "POST", path: "api/sync/plan", body: body))
    }

    /// Merge asks first: refuses locally without explicit confirmation,
    /// before any network call.
    func syncMerge(local: [ManifestEntry], userConfirmed: Bool) async throws -> Data {
        guard userConfirmed else {
            throw NSError(domain: "WebTek", code: -1,
                          userInfo: [NSLocalizedDescriptionKey:
                                        "Merge asks first: confirm after seeing the diff."])
        }
        struct Payload: Encodable {
            let confirm: Bool
            let files: [ManifestEntry]
        }
        let body = try JSONEncoder().encode(Payload(confirm: true, files: local))
        return try ok(await transport.call(
            method: "POST", path: "api/sync/merge", body: body))
    }
}

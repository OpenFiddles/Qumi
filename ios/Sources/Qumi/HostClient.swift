import Foundation

/// Talks to a Qumi host server (qq running on Linux / Android / desktop).
///
/// ASSUMED CONTRACT — must be confirmed against the real qq server before
/// anyone relies on this: `POST {host}/chat` with JSON `{"message": "..."}`
/// returning JSON `{"reply": "..."}`. If qq's real endpoint differs, change
/// it here in one place. Until then every failure is reported honestly in
/// the UI; this client never invents a reply for her.
@MainActor
final class HostClient: ObservableObject {
    @Published var isSending = false
    @Published var lastError: String?

    private struct ChatRequest: Encodable { let message: String }
    private struct ChatResponse: Decodable { let reply: String }

    func send(_ message: String, hostURLString: String) async -> String? {
        lastError = nil
        let trimmed = hostURLString.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let base = URL(string: trimmed),
              base.scheme == "http" || base.scheme == "https" else {
            lastError = "No host server set. Add the address of the device hosting Qumi (this app cannot host her itself — see README)."
            return nil
        }
        isSending = true
        defer { isSending = false }
        do {
            var request = URLRequest(url: base.appendingPathComponent("chat"))
            request.httpMethod = "POST"
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.httpBody = try JSONEncoder().encode(ChatRequest(message: message))
            request.timeoutInterval = 30
            let (data, response) = try await URLSession.shared.data(for: request)
            guard let http = response as? HTTPURLResponse, (200..<300).contains(http.statusCode) else {
                lastError = "Host answered with an error status. Is qq's server running there?"
                return nil
            }
            return try JSONDecoder().decode(ChatResponse.self, from: data).reply
        } catch {
            lastError = "Could not reach the host: \(error.localizedDescription)"
            return nil
        }
    }
}

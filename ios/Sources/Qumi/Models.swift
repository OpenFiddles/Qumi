import Foundation

/// A recent chat. On the CLI this is keyed by session id; here the id is
/// whatever the host server reports. Scaffold: sessions are local stubs
/// until the host's session-list endpoint exists — see HostClient.
struct ChatSession: Identifiable, Codable, Hashable {
    var id: String
    var title: String
    var updatedAt: Date
}

/// A QBit sibling (opt-in only, per Qumi's rules). Scaffold model only;
/// creating/talking to QBits goes through the host server, not faked here.
struct QBit: Identifiable, Codable, Hashable {
    var id: String
    var name: String
}

struct ChatMessage: Identifiable, Codable, Hashable {
    enum Role: String, Codable { case user, qumi, system }
    var id: UUID = UUID()
    var role: Role
    var text: String

    /// Split Qumi's reasoning out of a reply. She reasons only inside
    /// <|think_s> ... <|think_e> (PDF plan); the UI shows that part in a
    /// clean collapsible, never mixed into the visible reply.
    var thinkPart: String? {
        guard let start = text.range(of: "<|think_s>"),
              let end = text.range(of: "<|think_e>"),
              start.upperBound <= end.lowerBound else { return nil }
        return String(text[start.upperBound..<end.lowerBound])
            .trimmingCharacters(in: .whitespacesAndNewlines)
    }

    var visiblePart: String {
        guard let start = text.range(of: "<|think_s>"),
              let end = text.range(of: "<|think_e>"),
              start.lowerBound <= end.upperBound else { return text }
        var copy = text
        copy.removeSubrange(start.lowerBound..<end.upperBound)
        return copy.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

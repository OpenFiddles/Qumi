import Foundation

/// A recent chat, as qq's GET /api/sessions reports it
/// ({id, preview, lines} — verified in qq/src/serve.rs).
struct ChatSession: Identifiable, Codable, Hashable {
    var id: String
    var preview: String
    var lines: Int
    var title: String { preview.isEmpty ? id : preview }
}

/// A QBit sibling (opt-in only, per Qumi's rules), as GET /api/qbits
/// reports it. Creating/talking to QBits goes through the host.
struct QBit: Identifiable, Codable, Hashable {
    var name: String
    var chunks: Int?
    var mood: Double?
    var curiosity: Double?
    var exchanges: Int?
    var id: String { name }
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

import SwiftUI

/// Solid Ember palette (baby sky blue + softened fiery orange).
/// Liquid Glass is applied only as a surface treatment on Apple OS
/// versions that support it (see Glass.swift); the palette itself is
/// solid Ember everywhere, matching the rest of OpenFiddles.
enum Ember {
    static let orange = Color(red: 1.00, green: 0.55, blue: 0.26)
    static let sky = Color(red: 0.54, green: 0.81, blue: 0.94)
    static let deepBlue = Color(red: 0.05, green: 0.10, blue: 0.28)
    static let sleepPurple = Color(red: 0.35, green: 0.20, blue: 0.65)
}

enum Appearance: String, CaseIterable, Identifiable {
    case system, light, dark
    var id: String { rawValue }
    var label: String { rawValue.capitalized }
    var colorScheme: ColorScheme? {
        switch self {
        case .system: return nil
        case .light: return .light
        case .dark: return .dark
        }
    }
}

enum Accent: String, CaseIterable, Identifiable {
    case ember, sky, purple, green, pink
    var id: String { rawValue }
    var label: String { rawValue.capitalized }
    var color: Color {
        switch self {
        case .ember: return Ember.orange
        case .sky: return Ember.sky
        case .purple: return Ember.sleepPurple
        case .green: return .green
        case .pink: return .pink
        }
    }
}

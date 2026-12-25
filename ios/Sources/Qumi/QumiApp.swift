import SwiftUI

/// Qumi (she/her) — Apple client scaffold.
///
/// Honest status: scaffold only. This app does NOT host a Qumi server and
/// does NOT run her brain on-device. Per Alyshia's PDF plan, Apple devices
/// connect to a host server (Linux/Android/desktop hosting qq) and cannot
/// host it themselves, to stay safe with Apple's App Store rules/TOS.
/// Nothing here generates fake replies: if no host is reachable, the chat
/// says so plainly.
@main
struct QumiApp: App {
    @AppStorage("appearance") private var appearanceRaw: String = Appearance.system.rawValue
    @AppStorage("accent") private var accentRaw: String = Accent.ember.rawValue

    var body: some Scene {
        WindowGroup {
            ContentView()
                .preferredColorScheme(Appearance(rawValue: appearanceRaw)?.colorScheme)
                .tint(Accent(rawValue: accentRaw)?.color ?? Ember.orange)
        }
    }
}

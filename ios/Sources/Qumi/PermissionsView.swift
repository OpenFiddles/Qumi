import SwiftUI

/// Permissions, off by default, with warnings (PDF plan).
///
/// Honest scaffold: these toggles only record the user's choice locally.
/// They do NOT request any OS permission yet, and flipping one grants
/// Qumi nothing until the real per-permission code (with the system
/// prompt) is built and reviewed. Several PDF permissions are simply
/// impossible on iOS (Apple does not offer them to apps at all) and are
/// labelled that way instead of being faked.
struct PermissionsView: View {
    struct Item: Identifiable {
        let id: String
        let title: String
        let detail: String
        let possibleOnApple: Bool
    }

    private let items: [Item] = [
        .init(id: "location", title: "Location",
              detail: "Sensitive. Only if you turn it on; iOS will still ask you itself.",
              possibleOnApple: true),
        .init(id: "health", title: "Health status",
              detail: "Sensitive. Would use HealthKit with Apple's own consent sheet.",
              possibleOnApple: true),
        .init(id: "notifications-read", title: "Read notifications",
              detail: "Not available to iOS apps. Possible on Android only.",
              possibleOnApple: false),
        .init(id: "screen-content", title: "See content on your screen",
              detail: "Not available to iOS apps outside a user-started screen share.",
              possibleOnApple: false),
        .init(id: "default-assistant", title: "Replace the default assistant",
              detail: "Apple does not allow replacing Siri. Android-only idea.",
              possibleOnApple: false),
        .init(id: "sms-calls", title: "SMS / call logs",
              detail: "Not available to iOS apps. Android-only, and sensitive there.",
              possibleOnApple: false),
        .init(id: "termux", title: "Run commands in Termux",
              detail: "Termux is an Android app; it does not exist on iOS.",
              possibleOnApple: false),
        .init(id: "admin", title: "Admin app",
              detail: "No device-admin concept for App Store apps on iOS.",
              possibleOnApple: false),
    ]

    var body: some View {
        Form {
            Section {
                Label(
                    "Only install Qumi from official OpenFiddles sources. Unofficial builds could be spies — your choice, your responsibility.",
                    systemImage: "exclamationmark.shield"
                )
                .font(.footnote)
                .foregroundStyle(.orange)
                Text("Everything below is off by default. Sensitive permissions are your decision, and she only trains from permitted data while asleep or when you force it.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
            Section("Permissions") {
                ForEach(items) { item in
                    PermissionRow(item: item)
                }
            }
        }
        .navigationTitle("Permissions")
    }
}

private struct PermissionRow: View {
    let item: PermissionsView.Item
    @AppStorage private var enabled: Bool

    init(item: PermissionsView.Item) {
        self.item = item
        _enabled = AppStorage(wrappedValue: false, "permission.\(item.id)")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Toggle(item.title, isOn: $enabled)
                .disabled(!item.possibleOnApple)
            Text(item.detail)
                .font(.footnote)
                .foregroundStyle(.secondary)
            if enabled && item.possibleOnApple {
                Text("Recorded as your choice. The real system permission request is not built yet, so nothing is shared.")
                    .font(.footnote)
                    .foregroundStyle(.orange)
            }
        }
        .padding(.vertical, 2)
    }
}

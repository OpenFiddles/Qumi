import SwiftUI
import UserNotifications
#if canImport(CoreLocation)
import CoreLocation
#endif

/// Permissions, off by default, with warnings (PDF plan).
///
/// Toggles record the user's choice locally (off by default). For the
/// two permissions wired so far — notifications and location — turning
/// the toggle on fires the real OS request; the OS prompt decides, and
/// a denial is shown honestly. Health (HealthKit consent sheet) and
/// mic/camera are not wired yet and say so. Several PDF permissions are
/// impossible on iOS and are labelled that way instead of faked.
struct PermissionsView: View {
    struct Item: Identifiable {
        let id: String
        let title: String
        let detail: String
        let possibleOnApple: Bool
    }

    private let items: [Item] = [
        .init(id: "location", title: "Location",
              detail: "Sensitive. Turning this on asks iOS itself; its prompt decides.",
              possibleOnApple: true),
        .init(id: "notifications", title: "Notifications (send)",
              detail: "Let Qumi nudge you. Turning this on asks iOS itself. Reading other apps' notifications stays impossible on iOS.",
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
    @State private var statusText: String =
        "Recorded as your choice. Nothing is shared until the OS grants it."

    init(item: PermissionsView.Item) {
        self.item = item
        _enabled = AppStorage(wrappedValue: false, "permission.\(item.id)")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Toggle(item.title, isOn: $enabled)
                .disabled(!item.possibleOnApple)
                .onChange(of: enabled) { newValue in
                    if newValue { requestSystemPermission() }
                }
            Text(item.detail)
                .font(.footnote)
                .foregroundStyle(.secondary)
            if enabled && item.possibleOnApple {
                Text(statusText)
                    .font(.footnote)
                    .foregroundStyle(.orange)
            }
        }
        .padding(.vertical, 2)
    }
}


extension PermissionRow {
    /// Real OS requests for the wired permissions. The system prompt is
    /// the decision; we only report its answer honestly.
    func requestSystemPermission() {
        switch item.id {
        case "notifications":
            UNUserNotificationCenter.current()
                .requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
                    DispatchQueue.main.async {
                        statusText = granted
                            ? "iOS granted notifications."
                            : "iOS said no. Qumi cannot notify you; the toggle alone grants nothing."
                    }
                }
        case "location":
            #if canImport(CoreLocation)
            LocationRequester.shared.request { granted in
                statusText = granted
                    ? "iOS granted location (when in use)."
                    : "iOS said no (or not yet). No location is shared."
            }
            #else
            statusText = "Location is not available on this platform."
            #endif
        default:
            statusText = "Recorded as your choice. The system request for this one is not wired yet, so nothing is shared."
        }
    }
}

#if canImport(CoreLocation)
/// One-shot location authorization requester (no tracking, no updates
/// are started here — this only asks).
final class LocationRequester: NSObject, CLLocationManagerDelegate {
    static let shared = LocationRequester()
    private let manager = CLLocationManager()
    private var completion: ((Bool) -> Void)?

    func request(completion: @escaping (Bool) -> Void) {
        self.completion = completion
        manager.delegate = self
        switch manager.authorizationStatus {
        case .authorizedWhenInUse, .authorizedAlways:
            completion(true)
        case .denied, .restricted:
            completion(false)
        default:
            manager.requestWhenInUseAuthorization()
        }
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        let granted = manager.authorizationStatus == .authorizedWhenInUse
            || manager.authorizationStatus == .authorizedAlways
        completion?(granted)
        completion = nil
    }
}
#endif

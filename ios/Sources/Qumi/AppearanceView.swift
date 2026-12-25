import SwiftUI

/// Appearance: light/dark/system + accent colour (PDF plan). On Apple
/// platforms there is no Material You; the accent picker is the equivalent
/// user choice, defaulting to solid Ember orange.
struct AppearanceView: View {
    @AppStorage("appearance") private var appearanceRaw: String = Appearance.system.rawValue
    @AppStorage("accent") private var accentRaw: String = Accent.ember.rawValue

    var body: some View {
        Form {
            Section("Mode") {
                Picker("Appearance", selection: $appearanceRaw) {
                    ForEach(Appearance.allCases) { mode in
                        Text(mode.label).tag(mode.rawValue)
                    }
                }
                .pickerStyle(.segmented)
            }
            Section("Accent colour") {
                ForEach(Accent.allCases) { accent in
                    Button {
                        withAnimation(.spring(response: 0.4, dampingFraction: 0.85)) {
                            accentRaw = accent.rawValue
                        }
                    } label: {
                        HStack {
                            Circle().fill(accent.color).frame(width: 22, height: 22)
                            Text(accent.label)
                            Spacer()
                            if accentRaw == accent.rawValue {
                                Image(systemName: "checkmark")
                            }
                        }
                    }
                    .buttonStyle(.plain)
                }
            }
            Section {
                Text("Liquid Glass surfaces appear automatically on Apple OS versions that support them; older versions use a material fallback with the same layout. Glass is Apple-only — Android and desktop stay solid Ember.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
        .navigationTitle("Appearance")
    }
}

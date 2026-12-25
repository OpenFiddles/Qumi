import SwiftUI

/// Sync / merge UI stub — honest, not functional yet.
///
/// Plan (PDF): the host server syncs her files (.neurons / qq.agent data)
/// between devices, asks "merge data from this device to the server?",
/// diffs, and merges like git branches. None of that protocol exists in
/// this scaffold, so the buttons are disabled and say why, rather than
/// pretending a sync happened. WebTek account sync is explicitly last.
struct SyncView: View {
    var body: some View {
        Form {
            Section("Sync with host") {
                Text("Not built yet. When it is, syncing will ask before merging this device's data into the host, show the diff, and merge like git branches — never silently overwrite her brain.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                Button("Sync now") {}
                    .disabled(true)
                Button("Merge this device into host…") {}
                    .disabled(true)
            }
            Section("WebTek account") {
                Text("WebTek (OpenFiddles account) sync is the last piece of the plan and is not implemented. See docs/WEBTEK.md in the repo.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
        .navigationTitle("Sync & merge")
    }
}

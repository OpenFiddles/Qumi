import SwiftUI
import CryptoKit

/// Sync / merge — real plan/diff UI, asked-first merge.
///
/// What works: local manifest (SHA-256 of this device's Qumi files),
/// host stats/sessions check, WebTek config + plan request, and the
/// pure diff (conflicts keep both versions). What does not exist yet:
/// a WebTek server (docs/WEBTEK.md, deliberately last) and a qq sync
/// endpoint — so the merge button explains that instead of pretending
/// a sync happened. Her brain is never silently overwritten.
struct SyncView: View {
    @AppStorage("hostURL") private var hostURL: String = ""
    @AppStorage("webtekURL") private var webtekURL: String = ""
    @State private var webtekToken: String =
        Keychain.read(account: "webtek-token") ?? ""
    @StateObject private var client = HostClient()
    @State private var status: String = ""
    @State private var localManifest: [ManifestEntry] = []
    @State private var plan: MergePlan?
    @State private var confirmMerge = false

    var body: some View {
        Form {
            Section("This device") {
                Button("Scan local Qumi files") { scanLocal() }
                if localManifest.isEmpty {
                    Text("No local files scanned yet. This app is a client; her brain lives on the host, so this is usually small.")
                        .font(.footnote).foregroundStyle(.secondary)
                } else {
                    ForEach(localManifest, id: \.path) { entry in
                        HStack {
                            Text(entry.path).font(.footnote)
                            Spacer()
                            Text("\(entry.bytes) B").font(.footnote)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            }
            Section("Host") {
                Button("Check host + show stats") {
                    Task {
                        if let stats = await client.fetchStats(hostURLString: hostURL) {
                            status = "Host reachable. chunks=\(stats.chunks ?? -1) "
                                + "exchanges=\(stats.exchanges ?? -1) "
                                + "sleeping=\(stats.sleeping == true)"
                        } else {
                            status = client.lastError ?? "Host unreachable."
                        }
                    }
                }
            }
            Section("WebTek account (last piece)") {
                TextField("https://webtek.example", text: $webtekURL)
                    #if os(iOS)
                    .keyboardType(.URL)
                    .autocapitalization(.none)
                    #endif
                SecureField("WebTek token (Keychain)", text: $webtekToken)
                    .onChange(of: webtekToken) { newValue in
                        Keychain.save(newValue, account: "webtek-token")
                    }
                Button("Ask WebTek for a merge plan") {
                    Task { await requestPlan() }
                }
                if let plan {
                    Text("Only here: \(plan.onlyLocal.count) · only remote: \(plan.onlyRemote.count) · identical: \(plan.identical.count) · conflicts (keep both): \(plan.conflicts.count)")
                        .font(.footnote)
                    ForEach(plan.conflicts, id: \.self) { path in
                        Label("Conflict: \(path) — both versions kept",
                              systemImage: "exclamationmark.triangle")
                            .font(.footnote).foregroundStyle(.orange)
                    }
                }
                Button("Merge this device into server…") { confirmMerge = true }
                    .disabled(plan == nil)
                Text("Merge asks first, shows the diff, and keeps both versions of conflicts — never silent overwrite. No WebTek server exists yet, so plan/merge will honestly fail to connect until it does.")
                    .font(.footnote).foregroundStyle(.secondary)
            }
            if !status.isEmpty {
                Section { Text(status).font(.footnote) }
            }
        }
        .navigationTitle("Sync & merge")
        .confirmationDialog(
            "Merge data from this device to the server?",
            isPresented: $confirmMerge, titleVisibility: .visible
        ) {
            Button("Merge (keep both on conflicts)") {
                Task { await doMerge() }
            }
            Button("Cancel", role: .cancel) {}
        }
    }

    private func scanLocal() {
        let fm = FileManager.default
        guard let docs = fm.urls(for: .documentDirectory, in: .userDomainMask).first
        else { return }
        var entries: [ManifestEntry] = []
        if let walker = fm.enumerator(at: docs, includingPropertiesForKeys: [.fileSizeKey]) {
            for case let url as URL in walker {
                guard let data = try? Data(contentsOf: url),
                      !url.hasDirectoryPath else { continue }
                let rel = url.path.replacingOccurrences(of: docs.path + "/", with: "")
                let hash = SHA256.hash(data: data)
                    .map { String(format: "%02x", $0) }.joined()
                entries.append(ManifestEntry(path: rel, sha256: hash, bytes: data.count))
            }
        }
        localManifest = entries.sorted { $0.path < $1.path }
        // Diff against an empty remote is the honest local-only plan
        // until a server answers with its manifest.
        plan = diffManifests(local: localManifest, remote: [])
    }

    private func webtekClient() -> WebTekClient? {
        guard let transport = URLSessionWebTekTransport(
            baseURLString: webtekURL, token: webtekToken) else {
            status = "WebTek needs an https base URL and a token (http only for localhost dev)."
            return nil
        }
        return WebTekClient(transport: transport)
    }

    private func requestPlan() async {
        guard let webtek = webtekClient() else { return }
        do {
            let data = try await webtek.syncPlan(local: localManifest)
            status = "Server plan: " + (String(data: data, encoding: .utf8) ?? "")
        } catch {
            status = "WebTek plan failed (no server yet?): \(error.localizedDescription)"
        }
    }

    private func doMerge() async {
        guard let webtek = webtekClient() else { return }
        do {
            let data = try await webtek.syncMerge(
                local: localManifest, userConfirmed: true)
            status = "Merged: " + (String(data: data, encoding: .utf8) ?? "")
        } catch {
            status = "Merge did not happen: \(error.localizedDescription)"
        }
    }
}

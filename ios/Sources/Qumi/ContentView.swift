import SwiftUI

enum Destination: Hashable {
    case chat
    case appearance
    case permissions
    case sync
}

/// Sidebar (recent chats + QBits) beside the main pane, per the PDF plan.
/// Lists load from the qq host (GET /api/sessions, /api/qbits); empty
/// states say so instead of showing seeded fake chats.
struct ContentView: View {
    @State private var destination: Destination = .chat
    @State private var sessions: [ChatSession] = []
    @State private var qbits: [QBit] = []
    @AppStorage("hostURL") private var hostURL: String = ""
    @StateObject private var client = HostClient()

    var body: some View {
        #if os(watchOS)
        // watchOS has no NavigationSplitView; a simple stack is the honest
        // small-screen layout. Chat is the whole point on a watch.
        NavigationStack {
            List {
                NavigationLink("Chat with Qumi") { ChatView() }
                NavigationLink("Appearance") { AppearanceView() }
                NavigationLink("Permissions") { PermissionsView() }
                NavigationLink("Sync") { SyncView() }
            }
            .navigationTitle("Qumi")
        }
        #else
        NavigationSplitView {
            sidebar
        } detail: {
            detail
        }
        #endif
    }

    private var sidebar: some View {
        List(selection: $destination) {
            Section("Recent chats") {
                if sessions.isEmpty {
                    Text("No chats yet — connect to a host server to load her sessions.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                ForEach(sessions) { session in
                    Label(session.title, systemImage: "bubble.left")
                        .tag(Destination.chat)
                }
            }
            Section("QBits") {
                if qbits.isEmpty {
                    Text("No QBits. QBits are opt-in only and are created on the host.")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                ForEach(qbits) { qbit in
                    Label(qbit.name, systemImage: "person.crop.circle")
                        .tag(Destination.chat)
                }
            }
            Section {
                Label("Chat", systemImage: "message").tag(Destination.chat)
                Label("Appearance", systemImage: "paintpalette").tag(Destination.appearance)
                Label("Permissions", systemImage: "lock.shield").tag(Destination.permissions)
                Label("Sync & merge", systemImage: "arrow.triangle.merge").tag(Destination.sync)
            }
        }
        .navigationTitle("Qumi")
        // Springy, math-based motion instead of stiff stock transitions.
        .animation(.spring(response: 0.45, dampingFraction: 0.85), value: destination)
        .task { await refreshSidebar() }
        .refreshable { await refreshSidebar() }
    }

    /// Real host data: recent sessions + QBits from qq. Empty (with the
    /// honest empty-state text) when no host is set/reachable.
    private func refreshSidebar() async {
        guard !hostURL.isEmpty else { return }
        sessions = await client.fetchSessions(hostURLString: hostURL)
        qbits = await client.fetchQBits(hostURLString: hostURL).qbits
    }

    @ViewBuilder
    private var detail: some View {
        switch destination {
        case .chat: ChatView()
        case .appearance: AppearanceView()
        case .permissions: PermissionsView()
        case .sync: SyncView()
        }
    }
}

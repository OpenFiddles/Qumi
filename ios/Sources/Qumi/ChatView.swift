import SwiftUI

/// Chat with Qumi through a host server. This device never hosts her
/// (Apple TOS safety, PDF plan) and never fakes her replies: no host or
/// an unreachable host shows an honest error, not a scripted line.
struct ChatView: View {
    @AppStorage("hostURL") private var hostURL: String = ""
    @State private var hostToken: String = Keychain.read(account: "qq-host-token") ?? ""
    @StateObject private var client = HostClient()
    @State private var messages: [ChatMessage] = []
    @State private var draft: String = ""
    /// Preview only: the real sleep state comes from the host. This toggle
    /// exists so the purple/blue starry sleep look (PDF visuals) can be
    /// checked without claiming she is actually asleep.
    @State private var sleepPreview: Bool = false
    @FocusState private var inputFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            hostBar
            messageList
            inputBar
        }
        .background(sleepBackground)
        .navigationTitle("Qumi")
        .animation(.spring(response: 0.5, dampingFraction: 0.85), value: sleepPreview)
        .animation(.spring(response: 0.4, dampingFraction: 0.85), value: inputFocused)
    }

    private var hostBar: some View {
        HStack(spacing: 8) {
            Image(systemName: "server.rack")
            TextField("Host server, e.g. http://192.168.1.20:8080", text: $hostURL)
                .textFieldStyle(.roundedBorder)
                #if os(iOS)
                .keyboardType(.URL)
                .autocapitalization(.none)
                #endif
            SecureField("Host token (if LAN)", text: $hostToken)
                .textFieldStyle(.roundedBorder)
                .onChange(of: hostToken) { newValue in
                    Keychain.save(newValue, account: "qq-host-token")
                }
            Toggle("Sleep preview", isOn: $sleepPreview)
                .toggleStyle(.switch)
                .fixedSize()
        }
        .padding(10)
        .qumiGlass(cornerRadius: 14)
        .padding(.horizontal, 10)
        .padding(.top, 8)
    }

    private var messageList: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 10) {
                if messages.isEmpty {
                    Text("Say hi once a host server is set above. She lives on the host; this app just talks to her.")
                        .foregroundStyle(.secondary)
                        .padding(.top, 24)
                }
                ForEach(messages) { message in
                    MessageBubble(message: message, sleepPreview: sleepPreview)
                }
                if client.isSending {
                    ProgressView("Waiting for her…")
                }
                if let error = client.lastError {
                    Label(error, systemImage: "exclamationmark.triangle")
                        .foregroundStyle(.orange)
                        .font(.footnote)
                }
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// Focus behaviour from the PDF fix list: the input expands while
    /// focused and settles back when not, instead of cluttering small
    /// screens. Spring animation, not a stiff stock transition.
    private var inputBar: some View {
        HStack(spacing: 8) {
            TextField("Talk to Qumi…", text: $draft, axis: .vertical)
                .textFieldStyle(.roundedBorder)
                .lineLimit(inputFocused ? 1...6 : 1...1)
                .focused($inputFocused)
                .onSubmit { Task { await send() } }
            Button {
                Task { await send() }
            } label: {
                Image(systemName: "arrow.up.circle.fill")
                    .font(.title2)
            }
            .disabled(draft.trimmingCharacters(in: .whitespaces).isEmpty || client.isSending)
        }
        .padding(10)
        .qumiGlass(cornerRadius: 18)
        .padding(.horizontal, 10)
        .padding(.bottom, 8)
    }

    @ViewBuilder
    private var sleepBackground: some View {
        if sleepPreview {
            ZStack {
                LinearGradient(
                    colors: [Ember.sleepPurple, Ember.deepBlue, Ember.sky.opacity(0.6)],
                    startPoint: .topLeading, endPoint: .bottomTrailing
                )
                // Deterministic star field (math, not a baked image).
                Canvas { context, size in
                    for i in 0..<90 {
                        let x = (Double(i) * 137.508).truncatingRemainder(dividingBy: Double(size.width))
                        let y = (Double(i) * 89.31).truncatingRemainder(dividingBy: Double(size.height))
                        let r = 1.0 + Double(i % 3) * 0.6
                        context.fill(
                            Path(ellipseIn: CGRect(x: x, y: y, width: r, height: r)),
                            with: .color(.white.opacity(0.75))
                        )
                    }
                }
            }
            .ignoresSafeArea()
        } else {
            Color.clear
        }
    }

    private func send() async {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        draft = ""
        messages.append(ChatMessage(role: .user, text: text))
        // Streaming: her bubble fills token by token; think lines land
        // in the collapsible. Final reply replaces the streamed text.
        var streamed = ""
        var thinkLines: [String] = []
        let placeholder = ChatMessage(role: .qumi, text: "…")
        messages.append(placeholder)
        let reply = await client.sendStreaming(text, hostURLString: hostURL) { event in
            switch event {
            case .token(let token):
                streamed += token + " "
                update(placeholder.id, text: streamed)
            case .think(let line):
                thinkLines.append(line)
            case .done, .error:
                break
            }
        }
        if let reply {
            let think = thinkLines.isEmpty
                ? ""
                : "<|think_s>\n" + thinkLines.joined(separator: "\n") + "\n<|think_e>\n"
            update(placeholder.id, text: think + reply)
        } else {
            messages.removeAll { $0.id == placeholder.id }
        }
    }

    private func update(_ id: UUID, text: String) {
        if let index = messages.firstIndex(where: { $0.id == id }) {
            messages[index].text = text
        }
    }
}

private struct MessageBubble: View {
    let message: ChatMessage
    let sleepPreview: Bool
    @State private var thinkExpanded: Bool = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let think = message.thinkPart {
                DisclosureGroup(isExpanded: $thinkExpanded) {
                    Text(think).font(.footnote).foregroundStyle(.secondary)
                } label: {
                    Label("Her thinking", systemImage: "brain")
                        .font(.footnote)
                }
            }
            Text(message.visiblePart)
        }
        .padding(10)
        .frame(maxWidth: 520, alignment: .leading)
        .background(bubbleColor, in: RoundedRectangle(cornerRadius: 16))
        .frame(maxWidth: .infinity, alignment: message.role == .user ? .trailing : .leading)
    }

    private var bubbleColor: Color {
        if sleepPreview { return Ember.sleepPurple.opacity(0.45) }
        return message.role == .user ? Ember.sky.opacity(0.35) : Ember.orange.opacity(0.22)
    }
}

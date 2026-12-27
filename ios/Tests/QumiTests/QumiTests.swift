import XCTest
@testable import Qumi

/// Offline tests: NDJSON parsing, merge diff, WebTek mock client.
/// No network, no host, no fake replies.
final class QumiTests: XCTestCase {
    func testParseStreamLines() {
        XCTAssertEqual(HostClient.parseStreamLine(#"{"type":"think","text":"[fact] hi"}"#),
                       .think("[fact] hi"))
        XCTAssertEqual(HostClient.parseStreamLine(#"{"type":"token","text":"hello"}"#),
                       .token("hello"))
        XCTAssertEqual(HostClient.parseStreamLine(#"{"type":"done","reply":"hello there"}"#),
                       .done(reply: "hello there"))
        XCTAssertEqual(HostClient.parseStreamLine(#"{"error":"boom"}"#), .error("boom"))
        XCTAssertNil(HostClient.parseStreamLine(""))
        XCTAssertNil(HostClient.parseStreamLine("not json"))
    }

    func testDiffKeepsConflicts() {
        let local = [ManifestEntry(path: "a", sha256: "1", bytes: 1),
                     ManifestEntry(path: "b", sha256: "2", bytes: 1),
                     ManifestEntry(path: "c", sha256: "3", bytes: 1)]
        let remote = [ManifestEntry(path: "a", sha256: "1", bytes: 1),
                      ManifestEntry(path: "b", sha256: "9", bytes: 1),
                      ManifestEntry(path: "d", sha256: "4", bytes: 1)]
        let plan = diffManifests(local: local, remote: remote)
        XCTAssertEqual(plan.identical, ["a"])
        XCTAssertEqual(plan.conflicts, ["b"])
        XCTAssertEqual(plan.onlyLocal, ["c"])
        XCTAssertEqual(plan.onlyRemote, ["d"])
    }

    func testWebTekMockAndMergeGate() async throws {
        let mock = MockWebTekTransport()
        mock.routes["GET api/me"] = (200, Data(#"{"name":"Alyshia"}"#.utf8))
        let client = WebTekClient(transport: mock)
        let me = try await client.me()
        XCTAssertTrue(String(data: me, encoding: .utf8)!.contains("Alyshia"))
        // Merge refuses without confirmation, before any call.
        do {
            _ = try await client.syncMerge(local: [], userConfirmed: false)
            XCTFail("merge must ask first")
        } catch {
            XCTAssertEqual(mock.calls.count, 1)
        }
        XCTAssertNil(URLSessionWebTekTransport(
            baseURLString: "http://webtek.example.com", token: "t"))
        XCTAssertNotNil(URLSessionWebTekTransport(
            baseURLString: "https://webtek.example.com", token: "t"))
    }

    func testThinkSplit() {
        let message = ChatMessage(role: .qumi,
                                  text: "<|think_s>\nreasoning\n<|think_e>\nhello")
        XCTAssertEqual(message.thinkPart, "reasoning")
        XCTAssertEqual(message.visiblePart, "hello")
    }
}

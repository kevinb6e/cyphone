import XCTest
#if canImport(SoftphoneCore)
@testable import SoftphoneCore
#else
@testable import Softphone
#endif

/// Task 3.2: pins the Swift helpers to the TS v2 UI behavior.
final class FormattingTests: XCTestCase {
    func testPrettyPeer() {
        XCTAssertEqual(prettyPeer(peer: nil), "—")
        XCTAssertEqual(prettyPeer(peer: ""), "—")
        XCTAssertEqual(prettyPeer(peer: "sip:alice@example.com"), "alice")
        XCTAssertEqual(prettyPeer(peer: "alice@example.com"), "alice")
        XCTAssertEqual(prettyPeer(peer: "1234"), "1234")
        let contacts = [Contact(id: 1, name: "Al", number: "sip:alice@example.com", favorite: false)]
        XCTAssertEqual(prettyPeer(peer: "sip:alice@example.com", contacts: contacts), "Al")
        XCTAssertEqual(
            prettyPeer(peer: "sip:1234@server", contacts: [Contact(id: 2, name: "Bob", number: "1234", favorite: false)]),
            "Bob")
    }

    func testInitials() {
        XCTAssertEqual(initials(name: "Alice Example"), "AE")
        XCTAssertEqual(initials(name: "alice@example.com"), "AE")
        XCTAssertEqual(initials(name: "bob"), "B")
        XCTAssertEqual(initials(name: ""), "?")
    }

    func testFormatDuration() {
        XCTAssertEqual(formatDuration(nil), "")
        XCTAssertEqual(formatDuration(5), "5s")
        XCTAssertEqual(formatDuration(125), "2m 5s")
    }

    func testFormatTimer() {
        let since = Date(timeIntervalSince1970: 1_000)
        XCTAssertEqual(formatTimer(since: since, now: Date(timeIntervalSince1970: 1_075)), "01:15")
        XCTAssertEqual(formatTimer(since: since, now: Date(timeIntervalSince1970: 999)), "00:00")
    }

    func testGroupLabel() {
        // Timezone/locale-robust: build dates relative to the local calendar
        // (mirrors the TS `groupLabel`, which also compares local days).
        let cal = Calendar.current
        let now = Date()
        let iso = ISO8601DateFormatter()
        iso.formatOptions = [.withInternetDateTime]
        XCTAssertEqual(groupLabel(iso: iso.string(from: now), now: now), "Today")
        let yesterday = cal.date(byAdding: .day, value: -1, to: now)!
        XCTAssertEqual(groupLabel(iso: iso.string(from: yesterday), now: now), "Yesterday")
        // Older dates render as "MMM d" in the current locale.
        var comps = DateComponents()
        comps.year = 2020
        comps.month = 3
        comps.day = 5
        comps.hour = 10
        let old = cal.date(from: comps)!
        let f = DateFormatter()
        f.dateFormat = "MMM d"
        XCTAssertEqual(groupLabel(iso: iso.string(from: old), now: now), f.string(from: old))
        XCTAssertEqual(groupLabel(iso: "garbage", now: now), "Older")
    }
}

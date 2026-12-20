import Foundation
import XCTest
#if canImport(SoftphoneMac)
@testable import SoftphoneCore
@testable import SoftphoneMac
#else
@testable import Softphone
#endif

/// Task 4.7 (unit half): the notification rule mirrors
/// `host.rs::handle_notifications` — incoming when unfocused, missed once.
final class NotifierTests: XCTestCase {
    private func snap(call: CallKind, peer: String = "sip:a@x", end: CallEnd? = nil) -> Snapshot {
        Snapshot(
            accounts: [AccountStatus(
                id: "1", address: "sip:a@x",
                state: AccountState(kind: .registered, reason: nil))],
            calls: call == .idle ? [] : [LiveCall(
                id: "1", accountId: "1", accountAddress: "sip:a@x",
                peer: peer, state: CallState(kind: call, end: end))])
    }

    private func ended(_ id: String, peer: String = "sip:a@x", kind: String) -> LiveCall {
        LiveCall(
            id: id, accountId: "1", accountAddress: "sip:a@x",
            peer: peer, state: CallState(kind: .ended, end: CallEnd(kind: kind, reason: nil)))
    }

    func testIncomingWhenUnfocused() {
        var n = Notifier()
        let r = n.poll(snapshot: snap(call: .incoming), focused: false, ended: [])
        XCTAssertEqual(r.first?.title, "Incoming Call")
        XCTAssertTrue(n.poll(snapshot: snap(call: .incoming), focused: false, ended: []).isEmpty,
                      "the same ringing call rings once")
        XCTAssertTrue(n.poll(snapshot: snap(call: .incoming), focused: true, ended: []).isEmpty)
    }

    func testMissedFiresOncePerCall() {
        var n = Notifier()
        let missed = ended("1", kind: "missed")
        XCTAssertEqual(
            n.poll(snapshot: snap(call: .idle), focused: true, ended: [missed]).first?.title,
            "Missed Call")
        XCTAssertTrue(
            n.poll(snapshot: snap(call: .idle), focused: true, ended: [missed]).isEmpty,
            "must not repeat")
        let second = ended("2", peer: "sip:b@x", kind: "missed")
        let both = n.poll(snapshot: snap(call: .idle), focused: true, ended: [second])
        XCTAssertEqual(both.count, 1, "a second ended call alerts on its own id")
        XCTAssertEqual(both.first?.body, "sip:b@x")
    }

    func testLocalEndIsSilent() {
        var n = Notifier()
        let local = ended("1", kind: "local")
        XCTAssertTrue(n.poll(snapshot: snap(call: .idle), focused: false, ended: [local]).isEmpty)
    }

    func testFailedEndIsSilent() {
        // The overlay names the failure class; the notifier stays missed-only.
        var n = Notifier()
        for (id, cls) in [("1", "declined"), ("2", "busy"), ("3", "notFound"), ("4", "unreachable"), ("5", "other")] {
            let failed = LiveCall(
                id: id, accountId: "1", accountAddress: "sip:a@x",
                peer: "sip:a@x",
                state: CallState(
                    kind: .ended,
                    end: CallEnd(
                        kind: "failed", reason: "603 Decline",
                        failureClass: cls, code: 603, cause: 16)))
            XCTAssertTrue(
                n.poll(snapshot: snap(call: .idle), focused: false, ended: [failed]).isEmpty,
                "class \(cls) must not notify")
        }
    }

    func testFailedEndDecodesClassCodeAndCause() throws {
        let json = """
            {"kind":"failed","reason":"603 Decline,Q.850;cause=16","class":"declined","code":603,"cause":16}
            """.data(using: .utf8)!
        let end = try JSONDecoder().decode(CallEnd.self, from: json)
        XCTAssertEqual(end.failureClass, "declined")
        XCTAssertEqual(end.code, 603)
        XCTAssertEqual(end.cause, 16)
        XCTAssertEqual(end.reason, "603 Decline,Q.850;cause=16")
    }

    func testEndWithoutClassStillDecodes() throws {
        // Payloads from an older core carry kind/reason only.
        let json = """
            {"kind":"failed","reason":"486 Busy Here"}
            """.data(using: .utf8)!
        let end = try JSONDecoder().decode(CallEnd.self, from: json)
        XCTAssertEqual(end.kind, "failed")
        XCTAssertNil(end.failureClass)
        XCTAssertNil(end.code)
        XCTAssertNil(end.cause)
    }

    func testEndedFailureKeepsCallOverlayVisibleForItsSnapshot() {
        let failed = LiveCall(
            id: "1", accountId: "1", accountAddress: "sip:a@x",
            peer: "sip:b@x",
            state: CallState(
                kind: .ended,
                end: CallEnd(
                    kind: "failed", reason: "603 Decline",
                    failureClass: "declined", code: 603, cause: 16)))

        XCTAssertTrue(callOverlayVisible(calls: [failed]))
        XCTAssertFalse(callOverlayVisible(calls: []))
    }

    func testCallOverlayVisibleIffSnapshotContainsNonIdleCall() {
        func call(_ kind: CallKind) -> LiveCall {
            LiveCall(
                id: "1", accountId: "1", accountAddress: "sip:a@x",
                peer: "sip:b@x", state: CallState(kind: kind))
        }

        XCTAssertFalse(callOverlayVisible(calls: [call(.idle)]))
        for kind in [CallKind.outgoing, .incoming, .active, .held, .ended] {
            XCTAssertTrue(callOverlayVisible(calls: [call(kind)]), "\(kind) owns the overlay")
        }
        XCTAssertTrue(callOverlayVisible(calls: [call(.idle), call(.active)]))
    }

    func testDialURLParsing() {
        // `sip:user@host` → `user@host`; `tel:+123` → `+123`.
        XCTAssertEqual(dialDest(scheme: "sip", absolute: "sip:alice@example.com",
                               user: "alice", host: "example.com"), "alice@example.com")
        XCTAssertEqual(dialDest(scheme: "tel", absolute: "tel:+123", user: nil, host: nil), "+123")
    }
}

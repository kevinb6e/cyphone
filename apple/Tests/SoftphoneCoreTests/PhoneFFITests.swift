import XCTest
#if canImport(SoftphoneCore)
@testable import SoftphoneCore
#else
@testable import Softphone
#endif

/// Task 3.1: register → call → hangup through the FFI with no UI.
/// Needs the Rust staticlib staged (`apple/scripts/build-rust.sh`).
/// All tests run over the null engine: no audio hardware, no keychain,
/// no network.
final class PhoneFFITests: XCTestCase {
    private func tempDir() -> String {
        let d = FileManager.default.temporaryDirectory
            .appendingPathComponent("ffi-xctest-\(UUID().uuidString)").path
        try! FileManager.default.createDirectory(atPath: d, withIntermediateDirectories: true)
        return d
    }

    private func nullPhone() throws -> Phone {
        guard let phone = Phone(nullEngineConfigDir: tempDir()) else {
            throw PhoneError.notAvailable
        }
        return phone
    }

    func testFFIVersion() {
        XCTAssertEqual(Phone.ffiVersion, 1)
    }

    func testRegisterCallHangup() throws {
        let phone = try nullPhone()
        var snap = try phone.snapshot()
        XCTAssertNil(snap.currentAccount)

        try phone.register(form: AccountForm(
            server: "sip.example.com", username: "alice", password: "secret",
            displayName: nil, transport: "udp", stunServer: nil))
        // Registration progresses asynchronously via the owner-thread poll.
        var registered = false
        for _ in 0..<100 {
            snap = try phone.snapshot()
            if snap.currentAccount != nil { registered = true; break }
            Thread.sleep(forTimeInterval: 0.05)
        }
        XCTAssertTrue(registered, "snapshot must show the account after register")

        // Events arrive through pollEvents (same 200 ms rhythm as the app).
        var sawSnapshot = false
        for _ in 0..<100 where !sawSnapshot {
            sawSnapshot = try phone.pollEvents().contains { $0.kind == "snapshot" }
            if !sawSnapshot { Thread.sleep(forTimeInterval: 0.05) }
        }
        XCTAssertTrue(sawSnapshot, "a snapshot event must arrive")

        let ua = try XCTUnwrap(snap.currentAccount?.id)
        let call = try phone.placeCall(ua: ua, dest: "sip:bob@example.com")
        snap = try phone.snapshot()
        XCTAssertEqual(snap.currentCall?.state.kind, .outgoing)
        try phone.hangup(call: call)
    }

    func testAccountSettingsRoundTrip() throws {
        let phone = try nullPhone()
        XCTAssertNil(try phone.accountSettings())
        try phone.saveAccount(form: AccountForm(
            server: "sip.example.com", username: "carol", password: "secret",
            displayName: "Carol", transport: "udp", stunServer: nil))
        let s = try phone.accountSettings()
        XCTAssertEqual(s?.username, "carol")
        XCTAssertEqual(s?.displayName, "Carol")
        XCTAssertEqual(s?.hasPassword, true)
        try phone.deleteAccount()
        XCTAssertNil(try phone.accountSettings())
    }

    func testContactsCRUD() throws {
        let phone = try nullPhone()
        let c = try phone.addContact(name: "Bob", number: "sip:bob@example.com", favorite: true)
        XCTAssertEqual(try phone.listContacts().count, 1)
        XCTAssertEqual(try phone.contactName(peer: "sip:bob@example.com"), "Bob")
        try phone.updateContact(id: c.id, name: "Bobby", number: "sip:bob@example.com", favorite: false)
        try phone.deleteContact(id: c.id)
        XCTAssertTrue(try phone.listContacts().isEmpty)
    }
}

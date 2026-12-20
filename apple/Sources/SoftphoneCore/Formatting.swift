/// Formatting helpers ported 1:1 from the TS v2 UI (`call-ui.ts`,
/// `recents.ts`). XCTest pins the behavior match.
import Foundation

/// Caller-ID display: contact match (exact / bare URI / user part) wins,
/// else the stripped URI user part, else the raw string.
public func prettyPeer(peer: String?, contacts: [Contact] = []) -> String {
    guard let peer, !peer.isEmpty else { return "—" }
    let bare: String
    if peer.lowercased().hasPrefix("sip:") {
        bare = String(peer.dropFirst(4))
    } else {
        bare = peer
    }
    let user = bare.split(separator: "@", maxSplits: 1).first.map(String.init) ?? ""
    if let hit = contacts.first(where: {
        $0.number == peer || $0.number == bare || (!user.isEmpty && $0.number == user)
    }) {
        return hit.name
    }
    if let at = bare.lastIndex(of: "@"), at != bare.startIndex {
        return String(bare[..<at])
    }
    return bare
}

/// Avatar initials: first letters of whitespace/@/.-separated parts, max 2.
public func initials(name: String) -> String {
    let parts = name.split { $0.isWhitespace || "@._-".contains($0) }
    let s = parts.compactMap(\.first).prefix(2)
    let out = String(s).uppercased()
    return out.isEmpty ? "?" : out
}

/// `75s` / `2m 5s` / `""` for nil (missed calls).
public func formatDuration(_ secs: Int64?) -> String {
    guard let secs else { return "" }
    if secs < 60 { return "\(secs)s" }
    return "\(secs / 60)m \(secs % 60)s"
}

/// Active-call timer `MM:SS`.
public func formatTimer(since: Date, now: Date = Date()) -> String {
    let s = max(0, Int(now.timeIntervalSince(since)))
    return String(format: "%02d:%02d", s / 60, s % 60)
}

/// Hour:minute for a row timestamp.
public func formatTime(iso: String) -> String {
    guard let d = parseISO(iso) else { return "" }
    let f = DateFormatter()
    f.timeStyle = .short
    f.dateStyle = .none
    return f.string(from: d)
}

/// `Today` / `Yesterday` / `Mar 5` / `Older` (mirrors `groupLabel` in TS).
public func groupLabel(iso: String, now: Date = Date()) -> String {
    guard let d = parseISO(iso) else { return "Older" }
    let cal = Calendar.current
    if cal.isDate(d, inSameDayAs: now) { return "Today" }
    if let y = cal.date(byAdding: .day, value: -1, to: now), cal.isDate(d, inSameDayAs: y) {
        return "Yesterday"
    }
    let f = DateFormatter()
    f.dateFormat = "MMM d"
    return f.string(from: d)
}

private func parseISO(_ iso: String) -> Date? {
    // Core writes `%Y-%m-%dT%H:%M:%SZ`; also accept a space separator.
    let s = iso.replacingOccurrences(of: " ", with: "T")
    let f = ISO8601DateFormatter()
    f.formatOptions = [.withInternetDateTime]
    return f.date(from: s)
}

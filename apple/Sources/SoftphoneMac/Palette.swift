/// Palette: iOS system colors for professional VoIP look.
/// Uses SwiftUI semantic colors that adapt to dark mode automatically.
/// Replaces the previous Discord-derived hardcoded hex values.
import SwiftUI

enum Palette {
    /// Primary accent — links, active tab, interactive elements.
    static let accent = Color.accentColor

    /// Answer / place call.
    static let call = Color.green

    /// End call / missed / destructive.
    static let danger = Color.red

    /// Warning / registering state.
    static let warning = Color.orange

    /// Keypad button background.
    static let keypadButton = Color(nsColor: .tertiarySystemFill)

    /// Call screen dark surface.
    static let callSurface = Color(red: 0x1C / 255, green: 0x1C / 255, blue: 0x1E / 255)

    /// Call screen control button background.
    static let callControl = Color(red: 0x3A / 255, green: 0x3A / 255, blue: 0x3C / 255)
}

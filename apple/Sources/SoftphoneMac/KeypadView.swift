/// T9-style dial keypad — primary dialing interface.
/// Circular buttons with digit + letter subtext, monospaced display,
/// green call button. Keyboard input supported.
#if canImport(SoftphoneCore)
import SoftphoneCore
#endif
import SwiftUI

struct KeypadView: View {
    @ObservedObject var model: PhoneViewModel
    
    // Represents the phone number in the view
    @State private var digits = ""
    
    // Top text field focus state
    @FocusState private var textFieldFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            Spacer()
                .frame(height: 12)

            // Editable number field — user can type, paste, edit like standard macOS text field
            HStack(spacing: 4) {
                TextField("Enter number", text: $digits)
                    .font(.system(size: 24, weight: .light, design: .monospaced))
                    .textFieldStyle(.plain)
                    .multilineTextAlignment(.center)
                    .focused($textFieldFocused)
                    .onSubmit { placeCall() }
                if !digits.isEmpty {
                    BackspaceButton {
                        digits = String(digits.dropLast())
                    } onLongPress: {
                        digits = ""
                    }
                }
            }
            .frame(height: 36)
            .padding(.horizontal, 20)
            .padding(.bottom, 6)

            // Keypad grid
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 3), spacing: 8) {
                ForEach(KeypadButton.all) { button in
                    KeypadButtonView(button: button) {
                        DTMFPlayer.shared.play(button.digit)
                        digits.append(button.digit)
                    } onLongPress: {
                        if button.digit == "0" {
                            digits.append("+")
                        }
                    }
                }
            }
            .padding(.horizontal, 24)

            // Call button
            Button {
                placeCall()
            } label: {
                Image(systemName: "phone.fill")
                    .font(.title3)
                    .foregroundStyle(.white)
                    .frame(width: 56, height: 56)
                    .background(Palette.call, in: Circle())
            }
            .buttonStyle(.plain)
            .disabled(!canCall)
            .opacity(canCall ? 1 : 0.5)
            .padding(.top, 12)
            .keyboardShortcut(.defaultAction)

            Spacer()
                .frame(height: 12)
        }
        .onAppear { textFieldFocused = true }
    }

    private var canCall: Bool {
        !digits.trimmingCharacters(in: .whitespaces).isEmpty
            && model.snapshot?.currentAccount?.state.kind == .registered
            && !isBusy
    }

    private var isBusy: Bool {
        guard let kind = model.snapshot?.currentCall?.state.kind else { return false }
        return kind == .outgoing || kind == .active || kind == .held
    }

    private func placeCall() {
        let d = digits.trimmingCharacters(in: .whitespaces)
        guard !d.isEmpty else { return }
        let priorError = model.lastError
        model.placeCall(dest: d)
        if model.lastError == priorError { digits = "" }
    }

}

// MARK: - Backspace button (tap = delete one, hold = clear all)

/// Same single-gesture pattern as KeypadButtonView: tap and long-press are
/// decided by duration so a held click can never fire both.
struct BackspaceButton: View {
    let onTap: () -> Void
    let onLongPress: () -> Void

    @State private var pressStart: Date?

    var body: some View {
        Image(systemName: "delete.backward")
            .font(.body)
            .foregroundStyle(.secondary)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { _ in
                        if pressStart == nil { pressStart = Date() }
                    }
                    .onEnded { _ in
                        let held = pressStart.map { Date().timeIntervalSince($0) } ?? 0
                        pressStart = nil
                        if held >= 0.5 { onLongPress() } else { onTap() }
                    }
            )
    }
}

// MARK: - Keypad button model

struct KeypadButton: Identifiable {
    let digit: String
    let letters: String
    var id: String { digit }

    static let all: [KeypadButton] = [
        KeypadButton(digit: "1", letters: ""),
        KeypadButton(digit: "2", letters: "ABC"),
        KeypadButton(digit: "3", letters: "DEF"),
        KeypadButton(digit: "4", letters: "GHI"),
        KeypadButton(digit: "5", letters: "JKL"),
        KeypadButton(digit: "6", letters: "MNO"),
        KeypadButton(digit: "7", letters: "PQRS"),
        KeypadButton(digit: "8", letters: "TUV"),
        KeypadButton(digit: "9", letters: "WXYZ"),
        KeypadButton(digit: "*", letters: ""),
        KeypadButton(digit: "0", letters: "+"),
        KeypadButton(digit: "#", letters: ""),
    ]
}

// MARK: - Individual keypad button

struct KeypadButtonView: View {
    let button: KeypadButton
    let onTap: () -> Void
    let onLongPress: () -> Void

    @State private var isPressed = false
    @State private var pressStart: Date?

    var body: some View {
        VStack(spacing: 1) {
            Text(displayDigit)
                .font(.system(size: 20, weight: .light))
            if !button.letters.isEmpty {
                Text(button.letters)
                    .font(.system(size: 8, weight: .medium))
                    .tracking(1.2)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(width: 60, height: 60)
        .background(
            Circle()
                .fill(Palette.keypadButton)
                .opacity(isPressed ? 0.6 : 1)
        )
        .contentShape(Circle())
        // Single drag gesture: tap and long-press decided by duration, so a
        // held click can never fire both (onTapGesture + onLongPressGesture do).
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { _ in
                    if pressStart == nil {
                        pressStart = Date()
                        withAnimation(.easeOut(duration: 0.1)) { isPressed = true }
                    }
                }
                .onEnded { _ in
                    withAnimation(.easeOut(duration: 0.15)) { isPressed = false }
                    let held = pressStart.map { Date().timeIntervalSince($0) } ?? 0
                    pressStart = nil
                    if held >= 0.5 { onLongPress() } else { onTap() }
                }
        )
    }

    private var displayDigit: String {
        button.digit
    }
}

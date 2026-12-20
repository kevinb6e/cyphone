/// Preferences window (spec native-macos-ui, `Cmd+,`): a toolbar-pane
/// settings surface with Accounts / Sound / Network panes. Accounts are
/// multi-account: a left list with add/remove and drag-to-reorder, plus a
/// right tab view (Account Information / Network). Network and Sound
/// settings persist in `settings.json` and `@AppStorage` respectively.
#if canImport(SoftphoneCore)
import SoftphoneCore
#endif
import SwiftUI

struct PreferencesView: View {
    @ObservedObject var model: PhoneViewModel

    // ── Sound pane (@AppStorage) ───────────────────────────────────────
    @AppStorage("soundInput") private var soundInput = ""
    @AppStorage("soundOutput") private var soundOutput = ""

    // ── Network pane global (settings.json) ────────────────────────────
    @State private var stunServer = ""

    // ── Accounts pane ──────────────────────────────────────────────────
    @State private var accounts: [AccountListItem] = []
    /// `enabledAccounts` as last read from settings.json — fallback for
    /// `saveGlobalSettings` when the accounts list failed to load.
    @State private var loadedEnabledAccounts: [String] = []
    @State private var selectedId: String?
    @State private var activeTab = AccountTab.information
    @State private var loaded = false
    @State private var savedUsername = ""
    @State private var accountError: String?
    @AppStorage("useKeychain") private var useKeychain = false
    @State private var keychainError: String?

    // Per-account draft fields (bound to the selected account).
    /// New accounts not yet persisted (FFI requires a password on first
    /// save, so `+` creates a local draft until Save succeeds).
    @State private var pendingAccounts: [AccountListItem] = []
    @State private var fullName = ""
    @State private var domain = ""
    @State private var userName = ""
    @State private var password = ""
    @State private var transport = "udp"

    // Sound pane device selection (loaded from model.devices).
    @State private var input = ""
    @State private var output = ""

    private enum AccountTab: String, Hashable {
        case information = "Account Information"
        case network = "Network"
    }

    private let transports = ["udp", "tcp", "tls"]

    var body: some View {
        TabView {
            accountsPane
                .tabItem { Label("Accounts", systemImage: "person.crop.circle") }
            soundPane
                .tabItem { Label("Sound", systemImage: "speaker.wave.2") }
            networkPane
                .tabItem { Label("Network", systemImage: "network") }
        }
        .frame(width: 600, height: 540)
        .onAppear { load() }
        .onChange(of: useKeychain) { _, enabled in
            if !enabled {
                // Switching to file-only: delete the Keychain backup for the
                // last-saved username so no stale entry can resurrect it.
                if !savedUsername.isEmpty {
                    _ = KeychainHelper.delete(
                        service: KeychainHelper.service,
                        account: savedUsername)
                }
            }
        }
        .onChange(of: selectedId) { _, _ in loadSelectedAccount() }
    }

    // MARK: - Accounts pane

    private var accountsPane: some View {
        HSplitView {
            accountList
                .frame(minWidth: 140, idealWidth: 160, maxWidth: 160)
            if let _ = selectedAccount {
                accountDetail
                    .frame(minWidth: 300)
            } else {
                Text("Select an account, or click + to add one.")
                    .foregroundStyle(.secondary)
                    .padding()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
    }

    private var selectedAccount: AccountListItem? {
        accounts.first { $0.id == selectedId }
    }

    private var selectedEnabled: Bool {
        selectedAccount?.enabled ?? false
    }

    private var selectedIsPending: Bool {
        guard let id = selectedId else { return false }
        return pendingAccounts.contains { $0.id == id }
    }

    /// Display name for the account list, falling back to the username and
    /// then to a placeholder so an unnamed draft never shows as an empty
    /// ("void") row.
    private func accountLabel(_ item: AccountListItem) -> String {
        if let name = item.settings.displayName, !name.isEmpty { return name }
        if !item.settings.username.isEmpty { return item.settings.username }
        return "New Account"
    }

    private var accountList: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Spacer()
                Button {
                    addAccount()
                } label: {
                    Image(systemName: "plus")
                }
                Button {
                    if let id = selectedId {
                        removeAccount(id: id)
                    }
                } label: {
                    Image(systemName: "minus")
                }
                .disabled(selectedId == nil)
            }
            .padding(6)
            Divider()
            List(selection: $selectedId) {
                ForEach(accounts) { item in
                    Text(accountLabel(item))
                        .tag(item.id)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .onMove(perform: moveAccounts)
            }
            .listStyle(.sidebar)
        }
    }

    private var accountDetail: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                // Bound directly to the persisted enabled flag so a failed
                // enable (e.g. registration error) snaps the toggle back.
                Toggle("Enable this account", isOn: Binding(
                    get: { selectedEnabled },
                    set: { on in
                        guard let id = selectedId else { return }
                        accountError = nil
                        do {
                            try model.direct.setAccountEnabled(id: id, enabled: on)
                        } catch {
                            accountError = "\(error)"
                        }
                        refreshAccounts()
                    }))
                .toggleStyle(.checkbox)
                .fixedSize()
                Spacer()
            }
            .padding(.horizontal, 20)
            .padding(.top, 20)
            .padding(.bottom, 12)
            if selectedEnabled {
                Text("Disable account to change settings.")
                    .font(.caption).foregroundStyle(.secondary)
                    .padding(.horizontal, 20)
            }
            if let err = accountError {
                Text(err).font(.caption).foregroundStyle(.red)
                    .padding(.horizontal, 20)
            }
            Divider()
            // Use segmented Picker instead of nested TabView to prevent macOS
            // from merging inner tab items into the outer Settings toolbar.
            Picker("", selection: $activeTab) {
                Text(AccountTab.information.rawValue).tag(AccountTab.information)
                Text(AccountTab.network.rawValue).tag(AccountTab.network)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .padding(.horizontal, 20)
            .padding(.top, 8)
            // macOS `Form` does not scroll on its own — this pane can be
            // taller than the fixed 600×540 preference window, so wrap the
            // per-tab content in a ScrollView (System Settings behavior).
            // The header (enable toggle + segmented picker) and Save button
            // stay pinned; only the form scrolls.
            ScrollView {
                Group {
                    switch activeTab {
                    case .information: informationTab
                    case .network: perAccountNetworkTab
                    }
                }
                .disabled(selectedEnabled)
            }
            .frame(maxHeight: .infinity)
            HStack {
                Spacer()
                Button("Save") { saveSelectedAccount() }
                    .buttonStyle(.borderedProminent)
                    .tint(Palette.accent)
                    .disabled(selectedEnabled)
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 12)
        }
    }

    private var informationTab: some View {
        Form {
            // ── Identity ──────────────────────────────────────────
            Section {
                TextField("Full Name", text: $fullName)
            } footer: {
                Text("Full Name is shown to the person you call.")
                    .foregroundStyle(.secondary)
            }

            // ── Credentials ───────────────────────────────────────
            Section {
                TextField("Domain", text: $domain)
                TextField("User Name", text: $userName)
                SecureField("Password", text: $password)
            } footer: {
                Text(selectedIsPending
                     ? "Domain and User Name are required to register. A password is required for a new account."
                     : "Domain and User Name are required to register. Password stored — leave blank to keep it.")
                    .foregroundStyle(.secondary)
            }

            // ── Security ──────────────────────────────────────────
            Section {
                Picker("Password storage", selection: $useKeychain) {
                    Text("Local file").tag(false)
                    Text("macOS Keychain").tag(true)
                }
            } footer: {
                Group {
                    if let kErr = keychainError {
                        Text(kErr).foregroundStyle(.red)
                    } else if useKeychain {
                        Text("Password is backed up to the macOS Keychain in addition to the file store.")
                    } else {
                        Text("Password is kept only in a local file with restricted permissions.")
                    }
                }
                .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
    }

    private var perAccountNetworkTab: some View {
        Form {
            Section {
                Picker("Transport", selection: $transport) {
                    ForEach(transports, id: \.self) { Text($0) }
                }
                .pickerStyle(.radioGroup)
            } footer: {
                Text("Transport defines how this account connects.")
                    .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
    }

    // MARK: - Sound pane

    private var soundPane: some View {
        ScrollView {
            Form {
                Section {
                    Picker("Sound input device", selection: $soundInput) {
                        Text("System default").tag("")
                        ForEach(model.devices.filter(\.hasInput)) { d in
                            Text(d.name).tag(d.name)
                        }
                    }
                    Picker("Sound output device", selection: $soundOutput) {
                        Text("System default").tag("")
                        ForEach(model.devices.filter(\.hasOutput)) { d in
                            Text(d.name).tag(d.name)
                        }
                    }
                } footer: {
                    Text("Devices used for call audio. Choose System default to follow macOS settings.")
                        .foregroundStyle(.secondary)
                }
                Section {
                    Button("Apply devices") {
                        model.setCallAudio(
                            input: soundInput.isEmpty ? nil : soundInput,
                            output: soundOutput.isEmpty ? nil : soundOutput)
                    }
                    if deviceFallback {
                        Text("Selected device unavailable — using system default.")
                            .font(.caption).foregroundStyle(.red)
                    }
                } footer: {
                    Text("Applies the selected input/output devices to the engine.")
                        .foregroundStyle(.secondary)
                }
            }
            .formStyle(.grouped)
        }
    }

    private var deviceFallback: Bool {
        let names = Set(model.devices.map(\.name))
        return (!soundInput.isEmpty && !names.contains(soundInput))
            || (!soundOutput.isEmpty && !names.contains(soundOutput))
    }

    // MARK: - Network pane (global)

    private var networkPane: some View {
        ScrollView {
            Form {
                Section {
                    TextField("STUN server", text: $stunServer)
                } footer: {
                    Text("A STUN server for NAT traversal.")
                        .foregroundStyle(.secondary)
                }
                Section {
                    Button("Save Network settings") { saveGlobalSettings() }
                        .buttonStyle(.borderedProminent)
                        .tint(Palette.accent)
                    Text("STUN is applied to the engine on save.")
                        .font(.caption).foregroundStyle(.secondary)
                }
            }
            .formStyle(.grouped)
        }
    }

    // MARK: - actions

    private func addAccount() {
        let fresh = StoredAccount(
            server: "sip.example.com",
            username: "",
            displayName: nil,
            transport: "udp",
            stunServer: nil,
            position: nil)
        // Local draft only — the FFI rejects a first save without a
        // password, so the account is persisted on Save, not on `+`.
        let id = UUID().uuidString
        pendingAccounts.append(AccountListItem(id: id, settings: fresh, enabled: false))
        refreshAccounts()
        selectedId = id
    }

    private func removeAccount(id: String) {
        if pendingAccounts.contains(where: { $0.id == id }) {
            // Never persisted — just drop the local draft. No FFI delete,
            // no Keychain cleanup (nothing was ever saved).
            pendingAccounts.removeAll { $0.id == id }
        } else {
            try? model.direct.deleteAccount(id: id)
            // Clean up the Keychain backup for the account's username.
            if let item = accounts.first(where: { $0.id == id }),
               !item.settings.username.isEmpty {
                _ = KeychainHelper.delete(
                    service: KeychainHelper.service,
                    account: item.settings.username)
            }
        }
        if selectedId == id { selectedId = nil }
        refreshAccounts()
    }

    private func moveAccounts(from source: IndexSet, to destination: Int) {
        accounts.move(fromOffsets: source, toOffset: destination)
        // Persist the new display order by writing each account's `position`.
        for (index, item) in accounts.enumerated() {
            if let pending = pendingAccounts.firstIndex(where: { $0.id == item.id }) {
                pendingAccounts[pending].settings.position = index
                continue
            }
            var form = StoredAccountForm(from: item.settings)
            form.position = index
            try? model.direct.saveAccountForm(id: item.id, form: form, password: nil)
        }
        refreshAccounts()
    }

    private func refreshAccounts() {
        let persisted = (try? model.direct.listAccounts()) ?? []
        let persistedIds = Set(persisted.map(\.id))
        // Drop drafts that are now persisted.
        pendingAccounts.removeAll { persistedIds.contains($0.id) }
        // Merge drafts into the persisted order by `position` (drafts
        // without one go last) so drag-reordering a draft sticks. Original
        // index breaks ties (sort is not stable).
        let merged = (persisted + pendingAccounts)
            .enumerated()
            .sorted { ($0.element.settings.position ?? .max, $0.offset)
                < ($1.element.settings.position ?? .max, $1.offset) }
            .map(\.element)
        accounts = merged
        if selectedId != nil, accounts.first(where: { $0.id == selectedId }) == nil {
            selectedId = accounts.first?.id
        }
    }

    private func load() {
        guard !loaded else { return }
        loaded = true
        model.refreshDevices()
        refreshAccounts()
        loadGlobalSettings()
        if let first = accounts.first { selectedId = first.id }
    }

    private func loadGlobalSettings() {
        guard let s = try? model.direct.globalSettings() else { return }
        loadedEnabledAccounts = s.enabledAccounts
        stunServer = s.stunServer ?? ""
    }

    private func saveGlobalSettings() {
        // enabledAccounts must mirror the actual enabled rows — the selected
        // row is unrelated and would clobber them in settings.json. Fall
        // back to the last loaded value when the list is unavailable.
        let enabled = accounts.filter(\.enabled).map(\.id)
        let gs = GlobalSettings(
            enabledAccounts: accounts.isEmpty ? loadedEnabledAccounts : enabled,
            stunServer: stunServer.isEmpty ? nil : stunServer)
        try? model.direct.setGlobalSettings(gs)
    }

    private func loadSelectedAccount() {
        guard let item = selectedAccount else { return }
        apply(item.settings)
    }

    private func apply(_ s: StoredAccount) {
        fullName = s.displayName ?? ""
        domain = s.server
        userName = s.username
        transport = s.transport
        password = ""
        savedUsername = s.username
    }

    private func saveSelectedAccount() {
        guard let id = selectedId else { return }
        let s = StoredAccount(
            server: domain,
            username: userName,
            displayName: fullName.isEmpty ? nil : fullName,
            transport: transport,
            stunServer: stunServer.isEmpty ? nil : stunServer,
            position: selectedAccount?.settings.position)
        let form = StoredAccountForm(from: s)
        accountError = nil
        keychainError = nil
        let pw = password.isEmpty ? nil : password
        do {
            try model.direct.saveAccountForm(id: id, form: form, password: pw)
            savedUsername = userName
            refreshAccounts()
            if useKeychain, let p = pw {
                if !KeychainHelper.save(
                    service: KeychainHelper.service,
                    account: userName,
                    password: p) {
                    keychainError = "Failed to save password to the Keychain "
                        + "(it is still saved in the file store)."
                }
            }
        } catch {
            accountError = "\(error)"
        }
    }
}

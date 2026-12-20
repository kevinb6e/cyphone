/// Searchable contacts list with favorites section and alphabetical index.
/// Consumes existing Phone CRUD (list/search/add/update/delete contacts).
#if canImport(SoftphoneCore)
import SoftphoneCore
#endif
import SwiftUI

struct ContactsView: View {
    @ObservedObject var model: PhoneViewModel
    @State private var searchText = ""
    @State private var showingAddSheet = false

    var body: some View {
        List {
            if !favorites.isEmpty {
                Section("Favorites") {
                    ForEach(favorites) { contact in
                        ContactRow(contact: contact, onCall: { callContact(contact) })
                    }
                }
            }
            ForEach(alphabeticalSections, id: \.letter) { section in
                Section(String(section.letter)) {
                    ForEach(section.contacts) { contact in
                        ContactRow(contact: contact, onCall: { callContact(contact) })
                    }
                }
            }
            if filteredContacts.isEmpty {
                ContentUnavailableView(
                    searchText.isEmpty ? "No Contacts" : "No Results",
                    systemImage: searchText.isEmpty ? "person.crop.circle" : "magnifyingglass",
                    description: Text(searchText.isEmpty
                        ? "Add contacts to see them here."
                        : "No contacts matching \"\(searchText)\".")
                )
            }
        }
        .searchable(text: $searchText, prompt: "Search contacts")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button {
                    showingAddSheet = true
                } label: {
                    Image(systemName: "plus")
                }
                .help("Add contact")
            }
        }
        .sheet(isPresented: $showingAddSheet) {
            AddContactSheet(model: model)
        }
        .onAppear { model.refreshContacts() }
        .onChange(of: searchText) { _, query in
            if query.isEmpty { model.refreshContacts() }
        }
    }

    private var filteredContacts: [Contact] {
        if searchText.isEmpty {
            return model.contacts
        }
        return model.contacts.filter {
            $0.name.localizedCaseInsensitiveContains(searchText)
            || $0.number.contains(searchText)
        }
    }

    private var favorites: [Contact] {
        filteredContacts.filter(\.favorite)
    }

    private var nonFavorites: [Contact] {
        filteredContacts.filter { !$0.favorite }
    }

    private struct AlphaSection {
        let letter: Character
        let contacts: [Contact]
    }

    private var alphabeticalSections: [AlphaSection] {
        let sorted = nonFavorites.sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
        var sections: [Character: [Contact]] = [:]
        var order: [Character] = []
        for c in sorted {
            let letter = c.name.first?.uppercased().first ?? "#"
            if sections[letter] == nil { order.append(letter) }
            sections[letter, default: []].append(c)
        }
        return order.map { AlphaSection(letter: $0, contacts: sections[$0]!) }
    }

    private func callContact(_ contact: Contact) {
        model.placeCall(dest: contact.number)
    }
}

// MARK: - Contact row

struct ContactRow: View {
    let contact: Contact
    let onCall: () -> Void

    var body: some View {
        Button(action: onCall) {
            HStack(spacing: 12) {
                Text(initials(name: contact.name))
                    .font(.caption)
                    .fontWeight(.medium)
                    .foregroundStyle(.white)
                    .frame(width: 34, height: 34)
                    .background(Color.accentColor, in: Circle())
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 4) {
                        Text(contact.name)
                            .font(.body)
                            .foregroundStyle(.primary)
                        if contact.favorite {
                            Image(systemName: "star.fill")
                                .font(.caption2)
                                .foregroundStyle(.yellow)
                        }
                    }
                    Text(contact.number)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Image(systemName: "phone.fill")
                    .font(.subheadline)
                    .foregroundStyle(Palette.call)
            }
        }
        .buttonStyle(.plain)
    }
}

// MARK: - Add contact sheet

struct AddContactSheet: View {
    @ObservedObject var model: PhoneViewModel
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var number = ""
    @State private var favorite = false

    var body: some View {
        VStack(spacing: 16) {
            Text("New Contact")
                .font(.headline)
            Form {
                TextField("Name", text: $name)
                TextField("Number or SIP address", text: $number)
                Toggle("Favorite", isOn: $favorite)
            }
            HStack {
                Button("Cancel") { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button("Save") {
                    save()
                    dismiss()
                }
                .buttonStyle(.borderedProminent)
                .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty
                    || number.trimmingCharacters(in: .whitespaces).isEmpty)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding()
        .frame(width: 320)
    }

    private func save() {
        do {
            _ = try model.direct.addContact(
                name: name.trimmingCharacters(in: .whitespaces),
                number: number.trimmingCharacters(in: .whitespaces),
                favorite: favorite)
            model.refreshContacts()
        } catch {
            model.lastError = "\(error)"
        }
    }
}

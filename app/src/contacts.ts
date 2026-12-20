// The Annuaire section: Tous / Favoris, a search box, and rows that can star
// a contact, call them or delete them.
//
// The favourite flag has been persisted since the contacts table landed and
// nothing ever read it in a list — this is that reader. The filtering
// decision lives in contacts-filter.ts; this file puts it on screen.

import { api } from "./api.ts";
import { emptyState, icon, must, renderChips, rowShell, setText } from "./components.ts";
import { contactStatusLabel } from "./presence-view.ts";
import { countFavorites, filterContacts, fold, type ContactsFilter } from "./contacts-filter.ts";
import { initials } from "./format.ts";
import { t } from "./i18n.ts";
import { loadRemoteData, readyData, type RemoteData } from "./remote-data.ts";
import type { ContactDto } from "./types.ts";

export interface ContactsDeps {
  list: HTMLElement;
  chips: HTMLElement;
  search: { value: string | null; addEventListener(type: string, listener: () => void): void };
  form: HTMLFormElement;
  formTitle: HTMLElement;
  addButton: { addEventListener(type: string, listener: () => void): void };
  cancelButton: { addEventListener(type: string, listener: () => void): void };
  deleteButton: { hidden: boolean; addEventListener(type: string, listener: () => void): void };
  call: (number: string) => void;
  confirm: (message: string) => Promise<boolean>;
  onChanged: (contacts: ContactDto[]) => void;
  showErr: (e: unknown) => void;
  /** The core's presence status for a contact, or null when it has none
   *  (presence-mwi spec): only this decides whether a row gets a status
   *  line — a phone-number-only contact was never subscribed. */
  statusFor?: (contactId: number) => string | null;
}

export function createContacts(deps: ContactsDeps) {
  // One load state, read by every paint: a failed read stays failed across
  // repaints (search input, presence updates) until a retry succeeds,
  // instead of the cleared array reading as an empty book.
  let state: RemoteData<ContactDto[]> = { kind: "loading" };
  let filter: ContactsFilter = "all";
  let editing: ContactDto | null = null;

  const submitBtn = deps.form.querySelector<HTMLElement>("wa-button[type=submit]");

  function paint(): void {
    if (state.kind === "loading") {
      deps.chips.textContent = "";
      deps.list.textContent = "";
      renderEmptyState(t("contacts.loading"), false);
      return;
    }
    if (state.kind === "failed") {
      deps.chips.textContent = "";
      deps.list.textContent = "";
      renderEmptyState(t("contacts.failed"), true);
      return;
    }
    const book = state.data;
    renderChips(
      deps.chips,
      [
        { id: "all", label: t("filter.all"), count: book.length },
        { id: "favorites", label: t("filter.favorites"), count: countFavorites(book) },
      ],
      filter,
      (id) => {
        filter = id as ContactsFilter;
        paint();
      },
    );

    const visible = filterContacts(book, filter, deps.search.value ?? "");
    deps.list.textContent = "";
    if (visible.length === 0) {
      renderEmptyState(book.length === 0 ? t("contacts.empty") : t("filter.nothing"));
      return;
    }
    // Grouped like the history: a Favoris section first (the core already
    // sorts favorites ahead), then one section per initial. Without the
    // headers the favorites silently heading "Tous" reads as a sort bug.
    for (const group of groupContacts(visible, filter)) {
      if (group.label) {
        const title = document.createElement("h2");
        title.className = "section-title";
        title.textContent = group.label;
        deps.list.appendChild(title);
      }
      const card = document.createElement("div");
      card.className = "card rows-card";
      for (const c of group.contacts) card.appendChild(contactRow(c));
      deps.list.appendChild(card);
    }
  }

  function renderEmptyState(message: string, failed = false): void {
    const card = document.createElement("div");
    card.className = "card";
    const box = emptyState(card, message, failed);
    if (failed) {
      box.appendChild(actionButton(t("common.retry"), () => void refresh()));
    } else if ((readyData(state)?.length ?? 0) > 0) {
      // An empty book gets no inline add link: the toolbar disc above is
      // the one add affordance, as on Apple Contacts. Only a filtered-out
      // list needs its way back, in place.
      box.appendChild(
        actionButton(t("history.clearSearch"), () => {
          deps.search.value = "";
          filter = "all";
          paint();
        }),
      );
    }
    deps.list.appendChild(card);
  }

  function actionButton(label: string, onClick: () => void): HTMLElement {
    const b = document.createElement("wa-button");
    b.setAttribute("type", "button");
    b.setAttribute("appearance", "plain");
    b.setAttribute("variant", "brand");
    b.textContent = label;
    b.addEventListener("click", onClick);
    return b;
  }

  function groupContacts(
    visible: ContactDto[],
    activeFilter: ContactsFilter,
  ): { label: string | null; contacts: ContactDto[] }[] {
    const letters = (cs: ContactDto[]) => {
      const byLetter = new Map<string, ContactDto[]>();
      for (const c of cs) {
        const first = fold(c.name).charAt(0).toUpperCase();
        const key = /[A-Z]/.test(first) ? first : "#";
        const bucket = byLetter.get(key) ?? [];
        bucket.push(c);
        byLetter.set(key, bucket);
      }
      return [...byLetter.entries()]
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([label, contacts]) => ({ label, contacts }));
    };
    if (activeFilter !== "all") return letters(visible);
    const favorites = visible.filter((c) => c.favorite);
    const rest = letters(visible.filter((c) => !c.favorite));
    return favorites.length === 0
      ? rest
      : [{ label: t("filter.favorites"), contacts: favorites }, ...rest];
  }

  function contactRow(c: ContactDto): HTMLElement {
    const row = rowShell(editing?.id === c.id ? "editing" : "");
    // The pick is one real button (avatar + main); star and call are its
    // siblings outside it, so no target nests inside another. Delete is
    // not a row action at all any more: it lives in the edit form's foot,
    // with the other destructive precedent (the account editor).
    row.innerHTML =
      `<wa-button type="button" appearance="plain" variant="neutral" class="row-pick"></wa-button>` +
      `<div class="row-actions"></div>`;
    const pick = must<HTMLElement>(row, ".row-pick");
    pick.setAttribute("aria-label", t("contacts.editName", { name: c.name }));
    pick.innerHTML =
      `<span class="row-pick-stack">` +
      `<span class="row-av" aria-hidden="true"></span>` +
      `<span class="row-main"><span class="row-name"></span><span class="row-sub"></span>` +
      `<span class="row-status" hidden></span></span>` +
      `<span class="row-chevron" aria-hidden="true"></span>` +
      `</span>`;
    setText(row, ".row-av", initials(c.name));
    setText(row, ".row-name", c.name);
    must<HTMLElement>(row, ".row-name").title = c.name;
    setText(row, ".row-sub", c.number);
    must<HTMLElement>(row, ".row-sub").title = c.number;
    must<HTMLElement>(row, ".row-chevron").appendChild(icon("chevron"));
    // Presence (presence-mwi spec): the row shows a status line only when
    // the core reports one — a phone-number-only contact has none, and
    // `unknown` (never subscribed) draws nothing rather than a label
    // saying nothing.
    const statusLabel = contactStatusLabel(deps.statusFor?.(c.id));
    if (statusLabel) {
      setText(row, ".row-status", t(statusLabel));
      must<HTMLElement>(row, ".row-status").hidden = false;
    }
    pick.addEventListener("click", () => startEdit(c, row));

    must<HTMLElement>(row, ".row-actions").append(starButton(c), callButton(c));
    return row;
  }

  function callButton(c: ContactDto): HTMLElement {
    const b = document.createElement("wa-button");
    b.setAttribute("type", "button");
    b.setAttribute("appearance", "accent");
    b.setAttribute("variant", "brand");
    b.setAttribute("size", "s");
    b.className = "call-row-btn";
    b.setAttribute("aria-label", `${t("contacts.call")} ${c.name}`);
    b.appendChild(icon("phone"));
    b.addEventListener("click", () => deps.call(c.number));
    return b;
  }

  /// The star is filled and carries a different label when set, so its state
  /// does not rest on colour alone.
  function starButton(c: ContactDto): HTMLElement {
    const b = document.createElement("wa-button");
    b.setAttribute("type", "button");
    b.setAttribute("appearance", "plain");
    b.setAttribute("variant", "neutral");
    b.setAttribute("size", "s");
    b.className = "star-btn";
    b.setAttribute("aria-pressed", c.favorite ? "true" : "false");
    b.setAttribute("aria-label", c.favorite ? t("contacts.favoriteOn") : t("contacts.favorite"));
    b.appendChild(icon("star"));
    b.addEventListener("click", async () => {
      const next = !c.favorite;
      try {
        await api.updateContact(c.id, c.name, c.number, next);
        c.favorite = next;
        paint();
      } catch (err) {
        deps.showErr(err);
      }
    });
    return b;
  }

  let focusBack: HTMLElement | null = null;

  function fieldValue(name: string): { value: string | null } {
    return deps.form.elements.namedItem(name) as { value: string | null };
  }

  function focusNameField(): void {
    // Opening the form must be visible from wherever in the list the row
    // sits: scroll it into view, then land the caret in the name field.
    deps.form.scrollIntoView({ block: "nearest" });
    (fieldValue("name") as unknown as HTMLElement).focus?.();
  }

  function startEdit(c: ContactDto, rowEl?: HTMLElement): void {
    editing = c;
    fieldValue("name").value = c.name;
    fieldValue("number").value = c.number;
    deps.formTitle.textContent = t("contacts.editTitle");
    if (submitBtn) submitBtn.textContent = t("settings.save");
    deps.deleteButton.hidden = false;
    deps.form.hidden = false;
    deps.list.querySelector(".row.editing")?.classList.remove("editing");
    rowEl?.classList.add("editing");
    focusBack = rowEl?.querySelector<HTMLElement>(".row-pick") ?? null;
    focusNameField();
  }

  function openAddForm(): void {
    editing = null;
    deps.form.reset();
    deps.formTitle.textContent = t("contacts.addTitle");
    if (submitBtn) submitBtn.textContent = t("contacts.submit");
    deps.deleteButton.hidden = true;
    deps.form.hidden = false;
    deps.list.querySelector(".row.editing")?.classList.remove("editing");
    focusBack = deps.addButton as unknown as HTMLElement;
    focusNameField();
  }

  function cancelEdit(): void {
    editing = null;
    deps.form.reset();
    deps.form.hidden = true;
    deps.deleteButton.hidden = true;
    deps.list.querySelector(".row.editing")?.classList.remove("editing");
    focusBack?.focus?.();
    focusBack = null;
  }

  async function refresh(): Promise<void> {
    // The outcome is stored, not painted: paint() above renders `state`
    // whichever repaint asks, so a failed read is reported — not rendered
    // as an empty list (ui-shell spec) — and stays reported until a retry
    // succeeds.
    state = await loadRemoteData(() => api.getContacts());
    if (state.kind === "ready") deps.onChanged(state.data);
    paint();
  }

  function wire(): void {
    deps.search.addEventListener("input", paint);
    deps.addButton.addEventListener("click", () => {
      if (deps.form.hidden) openAddForm();
      else cancelEdit();
    });
    deps.cancelButton.addEventListener("click", cancelEdit);
    deps.deleteButton.addEventListener("click", async () => {
      if (!editing) return;
      if (!(await deps.confirm(t("contacts.deleteConfirm", { name: editing.name })))) return;
      try {
        await api.deleteContact(editing.id);
        cancelEdit();
        await refresh();
      } catch (err) {
        deps.showErr(err);
      }
    });
    deps.form.addEventListener("keydown", (e) => {
      if ((e as KeyboardEvent).key === "Escape") cancelEdit();
    });
    deps.form.addEventListener("submit", async (e) => {
      e.preventDefault();
      const name = (fieldValue("name").value ?? "").trim();
      const number = (fieldValue("number").value ?? "").trim();
      if (name === "" || number === "") {
        deps.showErr(new Error(t("contacts.required")));
        return;
      }
      try {
        if (editing) await api.updateContact(editing.id, name, number, editing.favorite);
        else await api.addContact(name, number);
        cancelEdit();
        await refresh();
      } catch (err) {
        deps.showErr(err);
      }
    });
  }

  return { refresh, paint, wire };
}

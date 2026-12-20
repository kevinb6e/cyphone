// The two pieces the Annuaire and the Historique both need: a chip bar and a
// list row. Not a component library — two functions, because two sections use
// them and the rest of the markup is written directly in index.html.

export interface Chip {
  id: string;
  label: string;
  count?: number;
}

/**
 * Render a chip bar. The chips filter mutually exclusively, so they are a
 * radio group, not independent toggles: every chip carries aria-checked.
 * `active` also gets the accent fill and the heavier weight, so the
 * selection survives a greyscale screenshot (design.md). A zero-count
 * filter other than "all" can only ever show the empty state, so it is
 * disabled instead of offering a guaranteed dead end.
 */
export function renderChips(
  container: HTMLElement,
  chips: Chip[],
  active: string,
  onPick: (id: string) => void,
): void {
  container.textContent = "";
  container.setAttribute("role", "radiogroup");
  for (const chip of chips) {
    const b = document.createElement("wa-button");
    b.setAttribute("type", "button");
    b.setAttribute("appearance", "outlined");
    b.setAttribute("variant", "neutral");
    b.setAttribute("size", "s");
    b.className = chip.id === active ? "chip on" : "chip";
    b.dataset.chip = chip.id;
    b.setAttribute("role", "radio");
    b.setAttribute("aria-checked", chip.id === active ? "true" : "false");
    if (chip.count !== undefined) {
      b.setAttribute("aria-label", `${chip.label}, ${chip.count}`);
      if (chip.count === 0 && chip.id !== "all") b.setAttribute("disabled", "");
    }
    const label = document.createElement("span");
    label.textContent = chip.label;
    b.appendChild(label);
    if (chip.count !== undefined) {
      const count = document.createElement("span");
      count.className = "count";
      count.textContent = String(chip.count);
      b.appendChild(count);
    }
    b.addEventListener("click", () => onPick(chip.id));
    container.appendChild(b);
  }
}

/// A group header between rows — the date in the history, nothing else today.
export function dayHeader(label: string): HTMLElement {
  const h = document.createElement("div");
  h.className = "day-label";
  h.textContent = label;
  return h;
}

export function emptyState(container: HTMLElement, message: string, failed = false): HTMLElement {
  const p = document.createElement("p");
  // A failed read is not an empty list: it gets its own class and its own
  // message, so "I could not read it" never renders as "there is nothing".
  p.className = failed ? "empty failed" : "empty";
  p.textContent = message;
  container.appendChild(p);
  return p;
}

/** Static markup only — every value is set with textContent afterwards, so a
 *  peer name or a contact name can never introduce markup. With `asButton`
 *  the row itself is the control (a plain WA button with a light-DOM stack
 *  inside): one keyboard-focusable target for the whole row, instead of a
 *  clickable div only the mouse and a nested disc could reach. */
export function rowShell(classes: string, asButton = false): HTMLElement {
  if (!asButton) {
    const row = document.createElement("div");
    row.className = `row ${classes}`;
    return row;
  }
  const row = document.createElement("wa-button");
  row.setAttribute("type", "button");
  row.setAttribute("appearance", "plain");
  row.setAttribute("variant", "neutral");
  row.className = `row ${classes}`;
  return row;
}

export function setText(row: HTMLElement, selector: string, text: string): void {
  const el = row.querySelector<HTMLElement>(selector);
  if (el) el.textContent = text;
}

/// The one element `selector` names under `root`. The rows are built from a
/// template literal a few lines above the call, so a miss is a programming
/// error, not a state to render around.
export function must<T extends Element>(root: ParentNode, selector: string): T {
  const el = root.querySelector<T>(selector);
  if (!el) throw new Error(`missing ${selector}`);
  return el;
}

/// An inline SVG reference to the sprite. `id` is one of the `i-*` symbols in
/// index.html, never anything from outside the app.
export function icon(name: string): SVGSVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#i-${name}`);
  svg.appendChild(use);
  return svg;
}

export const DIRECTION_ICON = {
  outgoing: "out",
  incoming: "in",
  missed: "missed",
} as const;

export const DIRECTION_CLASS = {
  outgoing: "dir-out",
  incoming: "dir-in",
  missed: "dir-missed",
} as const;


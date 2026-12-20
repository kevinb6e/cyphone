// Surfaces that have only been proven against a stand-in peer, never against
// a real PBX: call transfer, call forwarding, contact presence and the
// voicemail chip. They ship hidden, because a control that fails in front of a
// user costs more than one that is not there yet.
//
// Show them with `VITE_SHOW_UNTESTED=1 npm run dev` (or `npm run build`).
// Remove the gate once the Asterisk scenarios (`cargo test --ignored`) and a
// live PBX run have passed; the reasoning is in docs/development.md.

/// Reads the build's environment. Vite inlines `import.meta.env` here, which
/// is why this is a plain pass-through: wrapping it in a guard made the build
/// skip the substitution and the flag never reached the bundle. Outside Vite
/// (node --test) it is `undefined`, and the gate reads as "hidden".
export function untestedFrom(env: unknown): boolean {
  if (!env || typeof env !== "object" || !("VITE_SHOW_UNTESTED" in env)) return false;
  return env.VITE_SHOW_UNTESTED === "1";
}

/// Whether the unproven surfaces above are shown.
export const showUntested = untestedFrom(import.meta.env);

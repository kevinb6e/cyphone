//! Surfaces that are built but not shipped yet: call transfer, call
//! forwarding, contact presence and message-waiting.
//!
//! Their code, specs and tests stay in the tree, and a shipped build turns the
//! behaviour off here — nothing reaches the PBX: no REFER, no forwarding rule
//! written into the account, no presence SUBSCRIBE, and the engine's `mwi`
//! module is not loaded at all.
//!
//! Re-enable with the `unproven` cargo feature (`cargo build --features
//! unproven`), which the tests that exercise them are gated on too.

/// Whether the unproven surfaces above are live. One switch on purpose: the
/// four were decided together, and four flags would let them drift apart.
pub const UNPROVEN: bool = cfg!(feature = "unproven");

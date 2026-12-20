## Why

Two things the app cannot do, both asked for after looking at it running.

**Codec selection and priority.** The app negotiates whatever baresip
registered, in whatever order its modules happened to load. That is fine on a
LAN and wrong the moment a PBX offers several codecs: the user cannot choose
G.722 over G.711, cannot put Opus first on a wideband link, and cannot pin
PCMU alone when a device only speaks that. The engine has had the API for
this for years — `account_set_audio_codecs` takes a comma-separated preference
and `account_aucodecl` reports what the build actually registered. Nothing in
the core calls either.

**The sidebar cannot be collapsed.** A desktop shell that spends a fixed 240px
on navigation and cannot get it back is a shell that cannot be made smaller.
MaxiPBX's own console has a `«` toggle in the sidebar header; ours has a
media query that narrows the rail below 1100px and nothing else. On a wide
screen the user has no way to reclaim the space.

## What Changes

- **Audio codec selection and priority**, per account. The Paramètres section
  gains a *Codecs* card listing the codecs this build actually registered, in
  the order the engine prefers them, each movable up and down. The order is
  persisted with the account and applied when the account registers.
- **A collapsible sidebar**, toggled from a `«` in the sidebar header as the
  MaxiPBX console does. Collapsed is the same 64px rail the narrow-window
  layout already uses. The choice is remembered.
- **G.722 and Opus compiled in**, each gated on its library being present at
  build time, so the card has wideband codecs to order. G.729 is not available
  at all: baresip 4.11.0 has no such module.

### Not in this change

No codec discovery beyond what the build registered. `account_aucodecl`
reports the truth for this binary, so there is nothing to hardcode and no
per-platform list to keep in step.

G.729 is not offered, and cannot be: baresip 4.11.0 has no G.729 module at all.
Enabling it means writing a codec plugin against libbcg729, which is a new
module rather than a build flag. G.722 and Opus come for free once their
libraries are present, because baresip ships modules for both.

No codec *transcoding* and no per-call override: the order is set per account
and applies to the next registration. Changing it mid-call does not disturb a
call in progress.

No video codecs. `account_set_video_codecs` exists and is not exposed; there
is no video in this app.

## Impact

- `crates/baresip-sys/src/lib.rs` — two safe wrappers over `ua_account`,
  `account_set_audio_codecs` and `account_aucodecl`, and the preference
  applied inside `exec_add`.
- `crates/softphone-core/src/config.rs` — `AccountConfig.codecs`, validated.
- `crates/softphone-core/src/persistence.rs` — persisted with the account;
  absent means "engine default".
- `crates/softphone-ffi/src/lib.rs` — the C ABI gains the field, or does not:
  see design.md.
- `app/src-tauri/src/{model,commands,host}.rs` — the DTO and command.
- `app/src/{types,api,settings}.ts` — a Codecs card and its model.
- `app/src/nav.ts` — collapse state, header, toggle.

### Ordering

The `ui-shell` delta here is a `MODIFIED` of requirements `maxipbx-design`
introduces, which are still in that change rather than in `openspec/specs/`.
Both changes must archive in order: `maxipbx-design` first. `openspec
validate` reports this as an INFO, not an error.
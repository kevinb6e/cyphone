# Design

## The engine already has the API

baresip 4.11.0, the version this repo pins, exposes exactly what is needed:

```c
struct account *ua_account(const struct ua *ua);
int   account_set_audio_codecs(struct account *acc, const char *codecs);
struct list *account_aucodecl(const struct account *acc);
```

`struct ua` is opaque in the public header, which is why the wrapper needs
`ua_account` to reach the account at all.

`account_set_audio_codecs` takes a comma-separated preference in priority
order, the same shape baresip's own `config` uses. `account_aucodecl` walks
the codecs the modules registered *for this binary*, which is the answer to
"which codecs can I offer": no hardcoded list, nothing to keep in step across
platforms or build flags.

bindgen already allows `account_.*` and `ua_.*`, so both functions are bound
today. The change adds no new allowlist entry and no new header — only two
safe wrappers, which is why the whole feature is a few dozen lines of
`unsafe`-adjacent code confined to `baresip-sys`.

## What the core stores

`AccountConfig.codecs: Vec<String>`, ordered, where:

- **empty means "do not call the setter at all"** — the engine keeps its own
  default order. This matters: always sending a preference would silently
  change the audio of every existing install the first time it saves an
  account, and a user who has never opened the Codecs card has expressed no
  preference.
- **the values are codec names, screened like every other config field.** The
  string is split on commas by the engine, so a name carrying a comma, a
  semicolon, a quote, whitespace or an angle bracket would either widen the
  preference or break the surrounding format. The existing
  `baresip-sys::field_is_clean` predicate covers all of them, and
  `AccountConfig::validate` already calls into it — so codec names are screened
  by the same rule as the rest of the config, with no second screening rule.

The order is applied in `exec_add`, between `ua_alloc` and `ua_register`: the
preference has to be on the account before it registers, and the account line
is what registration hangs off.

A stored preference naming a codec this build does not have is not an error.
The engine ignores names it does not recognise, so a build that drops Opus
still registers with the rest of the list. The UI shows the missing ones
disabled rather than hiding them, because "you asked for Opus and this build
has none" is worth saying.

## What the FFI does about it

The C ABI is three files in sync (`crates/softphone-ffi/src/lib.rs`,
`apple/Sources/SoftphoneFFI/include/softphone_ffi.h`, `module.modulemap`) and
the macOS shell consumes it. Adding a field to a C struct is an ABI break for
a shell that has not been rebuilt, and `apple/` is mid-flight across four
other openspec changes.

So the FFI does **not** change. The codecs are a property of an account, and
the Swift shell reads accounts through a DTO that this change would have to
extend; that belongs with whoever next touches the FFI, not as a drive-by in a
desktop-UI change. The desktop shell reaches the same core through the Tauri
command surface, which has no such constraint.

## Two lists, one computation

Adding a codec means touching two build-time lists, and getting that wrong
fails silently in the worst way.

`crates/baresip-sys/build.rs` decides which codec modules cmake compiles into
`libbaresip.a`. `crates/baresip-sys/src/lib.rs`'s `default_config` decides which
modules baresip *loads* — and baresip loads only the modules its config names.
A module that is compiled and not named sits in the archive, registers nothing,
and reports nothing. No warning, no error: the card simply never offers that
codec, and the only symptom is an absence.

This crate has been bitten by the same shape before — the Linux audio backends
carry a comment about cmake dropping an unfound module and the link line
desyncing. Its existing answer re-probes `pkg-config` at *runtime* from
`linux_backend()`, which mirrors the build script but can disagree with it if
the dev package is removed after building.

The codecs do better: the build script emits the resolved list as
`cargo:rustc-env`, `lib.rs` exposes it as `CODEC_MODULES`, and the config is
generated from that. One computation decides what is built and what is loaded,
so they cannot disagree — and the integration test asserts that every module in
`CODEC_MODULES` is reported by the running engine, which is the failure the
audio backends warn about in prose.

The libraries are found by looking for the header, which is what baresip's own
`find_path` does. `libspandsp-dev` ships no `pkg-config` file on Debian, so a
`pkg-config` probe would miss it; the header is the thing both sides agree on.
Requesting and linking come from the same test, so the failure mode where the
link line and the module list disagree cannot arise either.

## Ordering, in one pure function

The Codecs card is a list with up and down. The reordering rule — move an
item, clamp at both ends, never produce a gap or a duplicate — is a pure
function over an array, so it is `codec-order.test.ts` with no DOM. The same
pattern as `settings-form.ts`, which exists because the form-fill decision
once shipped untested.

## The sidebar's three states, not two

`collapsed: boolean | null`, where `null` means *follow the window*. The
effective value is `explicit ?? (width < 1100)`.

The naive version — a boolean that starts `false` — gets one of two things
wrong. Resize the window across 1100px with the sidebar collapsed and it pops
back open against the user's wishes; or leave it collapsed, resize, and the
narrow layout fights the stored choice. `null` as a third state says exactly
what it means: *the user has not said*. The first resize decides, and after
that their explicit choice wins at every width.

Storing `null` rather than a boolean is also what makes "Reset to the window
default" expressible later without another key.

## Why the toggle lives in a sidebar header

MaxiPBX puts `«` beside the product name at the top of the sidebar. That is
where a person looks for it, and where it is out of the way of the sections.
The header is one row, and it is also where the "reduced to a rail" state can
name what it is — the collapsed rail keeps the toggle as the first row, with
the chevron turned the other way, so the way back is always in the same
place.
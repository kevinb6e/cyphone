//! The one OpenSSL-prefix resolution chain for this repo.
//!
//! Chain, first hit wins: `OPENSSL_ROOT_DIR` env -> `brew --prefix openssl@3`
//! -> the arch-aware Homebrew default (`/opt/homebrew` on aarch64,
//! `/usr/local` on x86_64, plus `/opt/openssl@3`).
//!
//! `build.rs` includes this same file via `#[path]` so the chain is defined
//! in exactly one place; `apple/scripts/build-rust.sh` mirrors it and stays
//! the single writer of `apple/.openssl-prefix` for SwiftPM/Xcode.

/// Homebrew's install prefix for `arch`: Apple Silicon vs Intel.
pub fn default_brew_prefix(arch: &str) -> &'static str {
    if arch == "aarch64" {
        "/opt/homebrew"
    } else {
        "/usr/local"
    }
}

/// The fallback OpenSSL prefix for `arch`, used when neither the env var
/// nor `brew` answers.
pub fn default_openssl_prefix(arch: &str) -> String {
    format!("{}/opt/openssl@3", default_brew_prefix(arch))
}

/// Pure resolution order: env, then brew, then the arch-aware default.
/// Empty or whitespace-only values are skipped. Split from the I/O so the
/// tests can drive every branch.
pub fn resolve(env_value: Option<&str>, brew_value: Option<&str>, arch: &str) -> String {
    for candidate in [env_value, brew_value] {
        if let Some(v) = candidate.map(str::trim).filter(|v| !v.is_empty()) {
            return v.to_string();
        }
    }
    default_openssl_prefix(arch)
}

/// The live chain: `OPENSSL_ROOT_DIR`, then `brew --prefix openssl@3`, then
/// the arch-aware default. Never empty.
pub fn openssl_root_dir() -> String {
    resolve(
        std::env::var("OPENSSL_ROOT_DIR").ok().as_deref(),
        brew_prefix_openssl().as_deref(),
        std::env::consts::ARCH,
    )
}

/// `brew --prefix openssl@3`, when Homebrew is installed and answers.
fn brew_prefix_openssl() -> Option<String> {
    let out = std::process::Command::new("brew")
        .args(["--prefix", "openssl@3"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_wins_over_brew_and_default() {
        assert_eq!(
            resolve(
                Some("/custom/ssl"),
                Some("/opt/homebrew/opt/openssl@3"),
                "aarch64"
            ),
            "/custom/ssl"
        );
    }

    #[test]
    fn brew_wins_over_default_when_env_absent() {
        assert_eq!(
            resolve(None, Some("/brew/prefix"), "x86_64"),
            "/brew/prefix"
        );
    }

    #[test]
    fn empty_values_are_skipped() {
        assert_eq!(
            resolve(Some("  "), Some(""), "aarch64"),
            default_openssl_prefix("aarch64")
        );
        assert_eq!(
            resolve(Some("\t"), None, "x86_64"),
            default_openssl_prefix("x86_64")
        );
    }

    #[test]
    fn default_is_arch_aware() {
        assert_eq!(
            resolve(None, None, "aarch64"),
            "/opt/homebrew/opt/openssl@3"
        );
        assert_eq!(resolve(None, None, "x86_64"), "/usr/local/opt/openssl@3");
    }

    #[test]
    fn env_value_is_trimmed() {
        assert_eq!(resolve(Some(" /x \n"), None, "x86_64"), "/x");
    }
}

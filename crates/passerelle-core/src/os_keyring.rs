//! The OS credential store, for sessions a CLI already signed in.
//!
//! The Antigravity CLI keeps its OAuth bundle in the platform store (the
//! Secret Service on Linux, the Keychain on macOS, the Credential Manager on
//! Windows). Reading is best-effort: a headless daemon may have no session
//! bus, and the caller then falls back to an exported token file.

/// Read a secret from the OS keyring, if the platform and session allow it.
pub fn get(service: &str, user: &str) -> Option<String> {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    {
        keyring::Entry::new(service, user)
            .ok()?
            .get_password()
            .ok()
            .filter(|secret| !secret.trim().is_empty())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (service, user);
        None
    }
}

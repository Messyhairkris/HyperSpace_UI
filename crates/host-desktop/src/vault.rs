//! Keys and passwords in Windows Credential Manager, where the person can see and remove them too
//! (Control Panel > Credential Manager > Windows Credentials, under "HyperSpace"). Windows keeps
//! them encrypted for this person's account.
//!
//! Elsewhere they are held in memory until the program closes: better asked for again than kept
//! somewhere unprotected.

use hs_runtime::secrets::Secrets;

/// The place a desktop front end keeps secrets.
pub fn secret_store() -> Box<dyn Secrets + Send> {
    #[cfg(windows)]
    let store = Box::new(windows::Vault::default());
    #[cfg(not(windows))]
    let store = Box::new(hs_runtime::secrets::InMemory::default());
    store
}

#[cfg(windows)]
mod windows {
    use std::collections::BTreeMap;

    use hs_runtime::secrets::{SecretId, Secrets};
    use keyring::{Entry, Error};

    /// Windows Credential Manager, with what was read so far at hand: the editor shows which
    /// secrets it has in every frame.
    #[derive(Default)]
    pub struct Vault {
        seen: BTreeMap<SecretId, Option<String>>,
    }

    /// The credential of `id`. Its name in Credential Manager says what it is for.
    fn entry(id: &SecretId) -> Result<Entry, String> {
        let target = format!("HyperSpace: {} for {} in {}", id.name, id.origin, id.stack);
        Entry::new_with_target(&target, "HyperSpace", &id.name).map_err(|e| words(&e))
    }

    fn words(e: &Error) -> String {
        match e {
            Error::TooLong(_, most) => format!("it is too long: Windows keeps at most {most} bytes"),
            other => format!("Windows Credential Manager: {other}"),
        }
    }

    impl Secrets for Vault {
        fn read(&mut self, id: &SecretId) -> Result<Option<String>, String> {
            if let Some(known) = self.seen.get(id) {
                return Ok(known.clone());
            }
            let value = match entry(id)?.get_secret() {
                Ok(bytes) => String::from_utf8(bytes).ok(),
                Err(Error::NoEntry) => None,
                Err(e) => return Err(words(&e)),
            };
            self.seen.insert(id.clone(), value.clone());
            Ok(value)
        }

        fn keep(&mut self, id: &SecretId, value: &str) -> Result<(), String> {
            entry(id)?.set_secret(value.as_bytes()).map_err(|e| words(&e))?;
            self.seen.insert(id.clone(), Some(value.to_string()));
            Ok(())
        }

        fn forget(&mut self, id: &SecretId) -> Result<(), String> {
            match entry(id)?.delete_credential() {
                Ok(()) | Err(Error::NoEntry) => {
                    self.seen.insert(id.clone(), None);
                    Ok(())
                }
                Err(e) => Err(words(&e)),
            }
        }

        fn place(&self) -> &'static str {
            "in Windows Credential Manager"
        }
    }

    #[cfg(test)]
    mod tests {
        use hs_runtime::secrets::{SecretId, Secrets};

        use super::Vault;

        /// Writes one credential of its own to the real Credential Manager and removes it again, so
        /// it runs only when asked: `cargo test -p hs-host-desktop -- --ignored credential`.
        #[test]
        #[ignore = "uses this account's real Credential Manager"]
        fn a_credential_is_kept_read_and_removed() {
            let id = SecretId {
                stack: format!("HyperSpace's own test {}", std::process::id()),
                origin: "https://api.example.com".into(),
                name: "test key".into(),
            };
            assert_eq!(Vault::default().read(&id).unwrap(), None);
            Vault::default().keep(&id, "not a real key, é").unwrap();
            // Another program's vault, with nothing at hand, reads what Windows has.
            let read = Vault::default().read(&id);
            let long = Vault::default().keep(&id, &"x".repeat(3000));
            let mut last = Vault::default();
            last.forget(&id).unwrap();
            last.forget(&id).unwrap();
            assert_eq!(read.unwrap().as_deref(), Some("not a real key, é"));
            assert!(long.unwrap_err().contains("at most 2560 bytes"));
            assert_eq!(Vault::default().read(&id).unwrap(), None, "removed");
        }
    }
}

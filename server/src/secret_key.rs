//! The key Turtle seals secrets with that people give it through the app,
//! such as a Backup Target's access token (ADR-0021). It comes from
//! `TURTLE_SECRET_KEY` and is kept nowhere else, so the database, or a
//! Backup of it, gives no such secret away without it.

use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN};

/// The setting that holds the key.
pub const SETTING: &str = "TURTLE_SECRET_KEY";

/// Marks what this version sealed, so another way of sealing can be told apart later.
const SEALED_PREFIX: &str = "v1:";

/// 32 random bytes. Never printed.
#[derive(Clone)]
pub struct SecretKey([u8; 32]);

impl std::fmt::Debug for SecretKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SecretKey(…)")
    }
}

/// Reads `TURTLE_SECRET_KEY`: 32 random bytes in base64, or nothing. A
/// value that is no such key stops Turtle, rather than have it seal with
/// a key the operator did not mean.
pub fn from_setting(value: Option<&str>) -> anyhow::Result<Option<SecretKey>> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else { return Ok(None) };
    let bytes = base64::engine::general_purpose::STANDARD.decode(value).ok();
    match bytes.and_then(|bytes| <[u8; 32]>::try_from(bytes).ok()) {
        Some(key) => Ok(Some(SecretKey(key))),
        None => anyhow::bail!("{SETTING} must be 32 random bytes in base64, as `openssl rand -base64 32` prints."),
    }
}

impl SecretKey {
    fn key(&self) -> LessSafeKey {
        LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &self.0).expect("a key of 32 bytes is one ChaCha20-Poly1305 takes"))
    }

    /// Seals `secret` for `context`, such as the row it is kept in, so it
    /// opens only there: a sealed secret copied into another row does not.
    pub fn seal(&self, secret: &str, context: &str) -> anyhow::Result<String> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|error| anyhow::anyhow!("no random numbers to seal with: {error}"))?;
        let mut sealed = secret.as_bytes().to_vec();
        self.key()
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(context.as_bytes()), &mut sealed)
            .map_err(|_| anyhow::anyhow!("sealing a secret failed"))?;
        let mut stored = nonce.to_vec();
        stored.extend(sealed);
        Ok(format!("{SEALED_PREFIX}{}", base64::engine::general_purpose::STANDARD.encode(stored)))
    }

    /// The secret sealed for `context`, or none when this key did not seal
    /// it there: it was sealed with a key since lost or changed.
    pub fn open(&self, sealed: &str, context: &str) -> Option<String> {
        let stored = base64::engine::general_purpose::STANDARD.decode(sealed.strip_prefix(SEALED_PREFIX)?).ok()?;
        if stored.len() < NONCE_LEN {
            return None;
        }
        let (nonce, rest) = stored.split_at(NONCE_LEN);
        let mut rest = rest.to_vec();
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let opened = self.key().open_in_place(nonce, Aad::from(context.as_bytes()), &mut rest).ok()?;
        String::from_utf8(opened.to_vec()).ok()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A key for tests, as `from_setting` reads it.
    pub fn key(byte: u8) -> SecretKey {
        from_setting(Some(&base64::engine::general_purpose::STANDARD.encode([byte; 32]))).unwrap().unwrap()
    }

    #[test]
    fn a_sealed_secret_opens_with_its_key_in_its_context_only() {
        let sealed = key(1).seal("ghp_secret", "target-1").unwrap();
        assert!(sealed.starts_with("v1:"), "{sealed}");
        assert!(!sealed.contains("ghp_secret"));
        assert_eq!(key(1).open(&sealed, "target-1").as_deref(), Some("ghp_secret"));
        assert_eq!(key(2).open(&sealed, "target-1"), None, "another key");
        assert_eq!(key(1).open(&sealed, "target-2"), None, "another row");
        assert_eq!(key(1).open("ghp_secret", "target-1"), None, "not sealed");
        assert_ne!(key(1).seal("ghp_secret", "target-1").unwrap(), sealed, "each sealing has its own nonce");
    }

    #[test]
    fn the_setting_is_32_bytes_in_base64_or_nothing() {
        assert!(from_setting(None).unwrap().is_none());
        assert!(from_setting(Some("  ")).unwrap().is_none());
        assert!(from_setting(Some(" AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA= ")).unwrap().is_some());
        for wrong in ["secret", "AAAA", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="] {
            let refused = from_setting(Some(wrong)).unwrap_err().to_string();
            assert!(refused.starts_with("TURTLE_SECRET_KEY must be 32 random bytes in base64"), "{wrong}: {refused}");
            assert!(!refused.contains(wrong), "the value is not printed");
        }
        assert!(!format!("{:?}", key(7)).contains('7'));
    }
}

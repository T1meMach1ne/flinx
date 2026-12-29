use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::Engine;
use flinx_db::SyncBundle;
use pbkdf2::pbkdf2_hmac;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;

const KDF_ITERATIONS: u32 = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedSyncEnvelope {
    #[serde(alias = "flint_e2ee")]
    pub flinx_e2ee: u8,
    pub kdf: String,
    pub iterations: u32,
    pub salt: String,
    pub nonce: String,
    pub ciphertext: String,
}

fn derive_key(passphrase: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, iterations, &mut key);
    key
}

/// Serialize a `SyncBundle` either as plaintext JSON (when `passphrase` is empty)
/// or as an AES-256-GCM authenticated ciphertext envelope (when `passphrase` is set).
pub fn encode_sync_payload(bundle: &SyncBundle, passphrase: &str) -> Result<String, String> {
    let plaintext = serde_json::to_string_pretty(bundle).map_err(|e| e.to_string())?;
    let pass = passphrase.trim();
    if pass.is_empty() {
        return Ok(plaintext);
    }

    let salt = *Uuid::new_v4().as_bytes();
    let nonce_full = *Uuid::new_v4().as_bytes();
    let nonce_bytes = &nonce_full[..12];

    let key = derive_key(pass, &salt, KDF_ITERATIONS);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("密钥初始化失败: {e}"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(nonce_bytes), plaintext.as_bytes())
        .map_err(|e| format!("端到端加密失败: {e}"))?;

    let env = EncryptedSyncEnvelope {
        flinx_e2ee: 1,
        kdf: "pbkdf2-hmac-sha256".to_string(),
        iterations: KDF_ITERATIONS,
        salt: base64::engine::general_purpose::STANDARD.encode(salt),
        nonce: base64::engine::general_purpose::STANDARD.encode(nonce_bytes),
        ciphertext: base64::engine::general_purpose::STANDARD.encode(ciphertext),
    };
    serde_json::to_string_pretty(&env).map_err(|e| e.to_string())
}

/// Decode a remote WebDAV sync payload. Auto-detects AES-256-GCM E2EE envelopes vs plaintext JSON.
/// Returns `(bundle, was_encrypted)`.
pub fn decode_sync_payload(raw: &str, passphrase: &str) -> Result<(SyncBundle, bool), String> {
    if let Ok(env) = serde_json::from_str::<EncryptedSyncEnvelope>(raw) {
        if env.flinx_e2ee == 1 {
            let pass = passphrase.trim();
            if pass.is_empty() {
                return Err("远端同步文件已开启端到端加密，请先填写「加密同步口令」".to_string());
            }
            let salt = base64::engine::general_purpose::STANDARD
                .decode(&env.salt)
                .map_err(|_| "远端加密文件 salt 格式损坏".to_string())?;
            let nonce_bytes = base64::engine::general_purpose::STANDARD
                .decode(&env.nonce)
                .map_err(|_| "远端加密文件 nonce 格式损坏".to_string())?;
            if nonce_bytes.len() != 12 {
                return Err("远端加密文件 nonce 长度无效".to_string());
            }
            let ciphertext = base64::engine::general_purpose::STANDARD
                .decode(&env.ciphertext)
                .map_err(|_| "远端加密文件密文格式损坏".to_string())?;

            let iters = env.iterations.clamp(10_000, 1_000_000);
            let key = derive_key(pass, &salt, iters);
            let cipher =
                Aes256Gcm::new_from_slice(&key).map_err(|e| format!("解密密钥初始化失败: {e}"))?;
            let plaintext = cipher
                .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
                .map_err(|_| "同步口令错误或远端密文已被篡改，解密失败".to_string())?;

            let bundle: SyncBundle = serde_json::from_slice(&plaintext)
                .map_err(|e| format!("解密后同步数据结构无效: {e}"))?;
            return Ok((bundle, true));
        }
    }

    let bundle: SyncBundle =
        serde_json::from_str(raw).map_err(|e| format!("远端同步文件格式无效: {e}"))?;
    Ok((bundle, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn sample_bundle() -> SyncBundle {
        let mut settings = HashMap::new();
        settings.insert("theme".to_string(), "dark".to_string());
        SyncBundle {
            version: "0.3.0".to_string(),
            exported_at: 1735296000000,
            settings,
            snippets: Vec::new(),
            scripts: Vec::new(),
            pinned_clipboard: Vec::new(),
        }
    }

    #[test]
    fn e2ee_roundtrip_and_wrong_passphrase() {
        let b = sample_bundle();
        let enc = encode_sync_payload(&b, "my-super-secret-pass").expect("encrypt");
        assert!(enc.contains("flinx_e2ee"));
        assert!(!enc.contains("1735296000000"));

        // Correct passphrase decrypts cleanly
        let (dec, was_enc) = decode_sync_payload(&enc, "my-super-secret-pass").expect("decrypt");
        assert!(was_enc);
        assert_eq!(dec.version, "0.3.0");
        assert_eq!(dec.settings.get("theme").map(String::as_str), Some("dark"));

        // Wrong passphrase must fail
        assert!(decode_sync_payload(&enc, "wrong-pass").is_err());
        // Missing passphrase must fail
        assert!(decode_sync_payload(&enc, "").is_err());

        // Plaintext roundtrip remains backwards-compatible
        let plain = encode_sync_payload(&b, "").expect("plain");
        let (dec_plain, was_enc_plain) = decode_sync_payload(&plain, "").expect("plain decode");
        assert!(!was_enc_plain);
        assert_eq!(dec_plain.version, "0.3.0");
    }
}

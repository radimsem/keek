use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
use std::num::NonZeroU32;

/// The password Chromium on Linux uses for `v10` values when it keeps no key in a keyring.
pub const PEANUTS: &[u8] = b"peanuts";
const SALT: &[u8] = b"saltysalt";
const IV: [u8; 16] = [0x20; 16];

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("the value doesn't decrypt with this key")]
    WrongKey,
}

pub fn chromium_key(password: &[u8]) -> [u8; 16] {
    let mut key = [0; 16];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA1,
        NonZeroU32::MIN,
        SALT,
        password,
        &mut key,
    );
    key
}

pub fn decrypt(ciphertext: &[u8], key: &[u8; 16]) -> Result<Vec<u8>, CryptoError> {
    cbc::Decryptor::<aes::Aes128>::new(key.into(), &IV.into())
        .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
        .map_err(|_| CryptoError::WrongKey)
}

#[cfg(test)]
mod tests {
    use super::{PEANUTS, chromium_key, decrypt};
    use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};

    fn test_encrypt(plain: &[u8], key: &[u8; 16]) -> Vec<u8> {
        cbc::Encryptor::<aes::Aes128>::new(key.into(), &[0x20; 16].into())
            .encrypt_padded_vec_mut::<Pkcs7>(plain)
    }

    #[test]
    fn a_v10_cookie_decrypts_with_the_peanuts_key() {
        let key = chromium_key(PEANUTS);
        let ciphertext = test_encrypt(b"made-up-value", &key);
        assert_eq!(decrypt(&ciphertext, &key).unwrap(), b"made-up-value");
        assert!(decrypt(&ciphertext, &chromium_key(b"other")).is_err());
    }
}

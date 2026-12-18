use crate::app::App;
use crate::error::{Result, INTERNAL};
use sha2::{Digest, Sha256};

use rand::{rngs::OsRng, Rng, RngCore};
use ring::aead::{Aad, Nonce};

pub(crate) fn digest(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

pub(crate) fn random() -> String {
    hex::encode(OsRng.gen::<[u8; 24]>())
}

impl App {
    pub(crate) fn seal(&self, secret: &str, context: &[u8]) -> Result<String> {
        let nonce = OsRng.gen::<[u8; 12]>();
        let mut data = secret.as_bytes().to_vec();
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(context),
                &mut data,
            )
            .map_err(|_| INTERNAL)?;
        Ok(hex::encode([nonce.as_slice(), &data].concat()))
    }
    pub(crate) fn open(&self, sealed: &str, context: &[u8]) -> Result<String> {
        let mut bytes = hex::decode(sealed).map_err(|_| INTERNAL)?;
        if bytes.len() < 12 {
            return Err(INTERNAL);
        }
        let (nonce, data) = bytes.split_at_mut(12);
        let plain = self
            .key
            .open_in_place(
                Nonce::try_assume_unique_for_key(nonce).map_err(|_| INTERNAL)?,
                Aad::from(context),
                data,
            )
            .map_err(|_| INTERNAL)?;
        String::from_utf8(plain.to_vec()).map_err(|_| INTERNAL)
    }
}

pub(crate) fn encryption_key(has_secrets: bool) -> std::io::Result<Vec<u8>> {
    use std::{fs, io::Write};
    let path = ".routir-key";
    if !std::path::Path::new(path).exists() {
        if has_secrets {
            return Err(std::io::Error::other(
                "已有加密数据，请先恢复原 .routir-key 文件",
            ));
        }
        let mut options = fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut bytes = [0; 32];
        OsRng.fill_bytes(&mut bytes);
        options.open(path)?.write_all(&bytes)?;
    }
    fs::read(path)
}

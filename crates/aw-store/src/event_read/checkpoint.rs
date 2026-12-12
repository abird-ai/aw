//! Fixed-size authenticated checkpoints. A fresh 256-bit salt derives a
//! single-use AEAD key for each token. Sealing the same position twice hides
//! whether a page skipped rows the reader could not see.
use crate::{
    db,
    event_placement::EventSelectorPlacement,
    event_scan,
    store_scope::{StorePos, StoreScope},
    Error, PrincipalId, Result,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ring::{aead, hkdf};
use rusqlite::Connection;
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

const PREFIX: &str = "ec1_";
const SALT: usize = 32;
const RAW: usize = SALT + 8 + aead::MAX_TAG_LEN;
const DOMAIN: &[u8] = b"aw-event-read-checkpoint-v1";

pub(super) struct Codec {
    secret: Zeroizing<[u8; 32]>,
    scope: [u8; 32],
}

pub(crate) fn initialize_key(tx: &rusqlite::Transaction<'_>) -> Result<()> {
    let mut secret = Zeroizing::new([0u8; 32]);
    getrandom::fill(secret.as_mut())
        .map_err(|_| Error::Storage("cannot generate Event checkpoint key"))?;
    db(tx.execute(
        "INSERT OR IGNORE INTO event_read_checkpoint_key(singleton, secret) VALUES(1, ?1)",
        [secret.as_slice()],
    ))?;
    Ok(())
}

impl Codec {
    pub(super) fn load(
        c: &Connection,
        store: &StoreScope,
        actor: &PrincipalId,
        read_scope: super::ReadScope<'_>,
        pattern: &str,
        placement: &EventSelectorPlacement,
    ) -> Result<Self> {
        let secret: [u8; 32] = db(c.query_row(
            "SELECT secret FROM event_read_checkpoint_key WHERE singleton=1",
            [],
            |r| r.get(0),
        ))?;
        let mut hash = Sha256::new();
        hash.update(DOMAIN);
        let origin = match read_scope {
            super::ReadScope::Host(origin) => origin,
            _ => "",
        };
        for coordinate in [actor.as_str(), origin] {
            hash.update((coordinate.len() as u64).to_be_bytes());
            hash.update(coordinate.as_bytes());
        }
        hash.update(event_scan::selector_hash(pattern));
        hash.update(placement.token(store));
        hash.update(store.restore_generation().to_be_bytes());
        if let super::ReadScope::Typed(schema) = read_scope {
            hash.update(b"typed-event-v1");
            for label in [&schema.extension, &schema.id] {
                hash.update((label.len() as u64).to_be_bytes());
                hash.update(label.as_bytes());
            }
            hash.update(schema.version.to_be_bytes());
        }
        Ok(Self {
            secret: Zeroizing::new(secret),
            scope: hash.finalize().into(),
        })
    }

    fn key(&self, salt: &[u8; SALT]) -> Result<aead::LessSafeKey> {
        let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(self.secret.as_slice());
        let info = [DOMAIN];
        let key = prk
            .expand(&info, &aead::CHACHA20_POLY1305)
            .map_err(|_| Error::Storage("invalid Event checkpoint key length"))?;
        Ok(aead::LessSafeKey::new(aead::UnboundKey::from(key)))
    }

    pub(super) fn seal(&self, position: StorePos) -> Result<String> {
        let mut raw = [0u8; RAW];
        let (salt, body) = raw.split_first_chunk_mut::<SALT>().unwrap();
        getrandom::fill(salt).map_err(|_| Error::Storage("cannot mint Event checkpoint"))?;
        let (payload, tag) = body.split_at_mut(8);
        payload.copy_from_slice(&position.get().to_be_bytes());
        let mac = self
            .key(salt)?
            .seal_in_place_separate_tag(
                aead::Nonce::assume_unique_for_key([0; aead::NONCE_LEN]),
                aead::Aad::from(&self.scope),
                payload,
            )
            .map_err(|_| Error::Storage("cannot seal Event checkpoint"))?;
        tag.copy_from_slice(mac.as_ref());
        Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(raw)))
    }

    pub(super) fn open(&self, checkpoint: &str) -> Result<Option<StorePos>> {
        let Some(encoded) = checkpoint.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        let mut raw = [0u8; RAW];
        if Some(encoded.len()) != base64::encoded_len(RAW, false)
            || URL_SAFE_NO_PAD.decode_slice(encoded, &mut raw) != Ok(RAW)
        {
            return Ok(None);
        }
        let (salt, body) = raw.split_first_chunk_mut::<SALT>().unwrap();
        let Ok(frame) = self.key(salt)?.open_in_place(
            aead::Nonce::assume_unique_for_key([0; aead::NONCE_LEN]),
            aead::Aad::from(&self.scope),
            body,
        ) else {
            return Ok(None);
        };
        let position = <[u8; 8]>::try_from(&*frame)
            .map_err(|_| Error::Storage("invalid Event checkpoint frame"))?;
        Ok(Some(StorePos::new(u64::from_be_bytes(position))))
    }
}

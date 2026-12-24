//! OpenConverter Rust core crate (Stage S1: NCM, QMC/musicex, KGG v5).
//!
//! Default features (`desktop`) enable `net` (`ureq`/`native-tls`/`urlencoding`),
//! `db` (`rusqlite`), and `pipeline`. Disabling default features yields a
//! pure-Rust offline decoder core suitable for Android UniFFI cross-compilation.

pub mod crypto_util;
pub mod ffmpeg;
pub mod kgg;
#[cfg(feature = "db")]
pub mod kgg_keys;
pub mod kgm;
pub mod kwm;
#[cfg(feature = "net")]
pub mod lyrics;
pub mod ncm;
#[cfg(feature = "desktop")]
pub mod pipeline;
#[cfg(feature = "desktop")]
pub mod plain_batch;
pub mod qmc;
pub mod qq_auth;
pub mod uc;

#[cfg(feature = "desktop")]
pub use pipeline::{convert_one, convert_one_with_progress, ConvertConfig, ConvertResult, SessionContext, PLAIN_AUDIO_EXTS};

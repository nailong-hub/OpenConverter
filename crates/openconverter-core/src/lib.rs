//! OpenConverter Rust core crate (Stage S1: NCM, QMC/musicex, KGG v5).

pub mod crypto_util;
pub mod ffmpeg;
pub mod kgg;
pub mod kgg_keys;
pub mod lyrics;
pub mod ncm;
pub mod pipeline;
pub mod qmc;
pub mod qq_auth;

pub use pipeline::{convert_one, ConvertConfig, ConvertResult, SessionContext};

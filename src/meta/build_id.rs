//! Build identity used when compiling tinyrust with tinyrust (`--cfg tinyrust`),
//! kept in sync with Stage 0's `build.rs` hash by `harness/bootstrap.sh`.

pub const BUILD_ID: u64 = 0x40e6bdf3c7ea19e4;
pub const STD_ID_SYMBOL: &str = "rs_std_40e6bdf3c7ea19e4";
pub const VERSION: &str = "tinyrust 0.6.0 (a Rust subset, milestone 6; build 40e6bdf3c7ea19e4)";

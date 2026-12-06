//! Build identity used when compiling tinyrust with tinyrust (`--cfg tinyrust`),
//! kept in sync with Stage 0's `build.rs` hash by `harness/bootstrap.sh`.

pub const BUILD_ID: u64 = 0xec40fcd2cd152d96;
pub const STD_ID_SYMBOL: &str = "rs_std_ec40fcd2cd152d96";
pub const VERSION: &str = "tinyrust 0.6.0 (a Rust subset, milestone 6; build ec40fcd2cd152d96)";

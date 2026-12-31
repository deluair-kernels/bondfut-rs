//! Sovereign futures analytics. Prices and payments are per 100, rates are decimals.
#![forbid(unsafe_code)]
mod basis;
mod exchange;
pub mod options;
pub use basis::*;
pub use exchange::*;
pub type Result<T> = std::result::Result<T, &'static str>;
pub mod files;
pub mod history;
pub mod inference;

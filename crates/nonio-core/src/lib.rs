//! nonio-core: the map format, and the checker that decides which of a map's claims the code backs.
//!
//! Parts are under the MIT license of NOTICE.

pub mod base;
pub mod check;
pub mod code;
pub mod edit;
pub mod export;
pub mod format;
pub mod repo;
pub mod roots;
pub mod screens;

pub use check::{check, settled_proposals, CheckOptions, CheckReport, ClaimCheck, Proof, Status};
pub use format::{parse_map, CodeMap, ParseResult};

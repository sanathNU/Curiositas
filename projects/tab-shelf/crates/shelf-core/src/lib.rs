//! Tab Shelf core: everything that doesn't touch the network or a database
//! handle. The Worker crate does the I/O; this crate decides what to do, so
//! almost all of it is testable with plain `cargo test`.

pub mod access;
pub mod error;
pub mod group;
pub mod id;
pub mod model;
pub mod onetab;
pub mod shares;
pub mod sql;
pub mod stash;
pub mod time;
pub mod tree;
pub mod validate;

pub use error::ShelfError;

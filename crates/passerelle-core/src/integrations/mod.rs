//! One declarative table of every provider and CLI Passerelle knows about.
//!
//! The registry is the source of truth for the GUI, the CLI and the
//! status document: adding an integration is a table entry, not a match arm.

pub mod registry;

pub use registry::{
    AuthKind, CacheMode, Integration, Invalidator, Status, INTEGRATIONS,
};

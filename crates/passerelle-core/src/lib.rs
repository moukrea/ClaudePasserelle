//! Passerelle core: native Anthropic passthrough plus multi-provider routing
//! for Claude Code. The daemon owns the proxy, the catalog and the control socket.
//! The Tauri app and the CLI are both thin clients over the control socket.

pub mod bascule;
pub mod catalog;
pub mod claude_mod;
pub mod config;
pub mod control;
pub mod daemon;
pub mod doctor;
pub mod hosts;
pub mod install;
pub mod integrations;
pub mod logs;
pub mod oauth;
pub mod os_keyring;
pub mod paths;
pub mod projection;
pub mod providers;
pub mod proxy;
pub mod ranking;
pub mod service;
pub mod settings;
pub mod state;
pub mod store;
pub mod tiers;
pub mod update;
pub mod usage;
pub mod vault;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

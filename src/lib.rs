#![allow(
    clippy::collapsible_if,
    clippy::large_enum_variant,
    clippy::needless_range_loop
)]

pub mod acp;
pub mod agent;
pub mod auth;
pub mod catalog;
pub mod config;
pub mod error;
pub mod events;
pub mod mcp;
pub mod messages;
pub mod providers;
pub mod skills;
pub mod subagent;
pub mod tools;
pub mod update;
pub mod worktree;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

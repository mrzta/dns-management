//! Cloudflare DNS engine shared by the Windows, Android and Ubuntu apps and the MCP server.
mod analysis;
#[cfg(target_os = "android")]
mod android;
pub mod catalog;
pub mod client;
mod ffi;
mod history;
mod http;
pub mod mcp;
pub mod protect;
mod records;
mod sample;
mod setups;
mod snapshots;

pub use client::{Client, Error, Kind};

/// What messages call the thing this runs on.
const DEVICE: &str = if cfg!(target_os = "android") { "device" } else { "PC" };

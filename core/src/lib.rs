//! Cloudflare DNS engine shared by the desktop app and the MCP server.
mod analysis;
mod catalog;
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

//! Async client side of the `hyprland-ctld` daemon over D-Bus.

mod client;

pub(crate) use client::daemon_client;

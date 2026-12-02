// Copyright 2024 System76 <info@system76.com>
// SPDX-License-Identifier: GPL-3.0-only

use cosmic::Apply;

pub async fn set_username(connection_name: &str, username: &str) -> Result<(), String> {
    tokio::process::Command::new("nmcli")
        .args(["con", "mod", connection_name, "vpn.user-name", username])
        .output()
        .await
        .apply(crate::utils::map_stderr_output)
}

pub async fn add_fallback(connection_name: &str) -> Result<(), String> {
    tokio::process::Command::new("nmcli")
        .args([
            "con",
            "mod",
            connection_name,
            "+vpn.data",
            "data-ciphers=AES-256-GCM:AES-128-GCM:CHACHA20-POLY1305:AES-256-CBC:AES-128-CBC",
        ])
        .output()
        .await
        .apply(crate::utils::map_stderr_output)
}

pub async fn connect(connection_name: &str) -> Result<(), String> {
    tokio::process::Command::new("nmcli")
        .args(["con", "up", connection_name])
        .output()
        .await
        .apply(crate::utils::map_stderr_output)
}
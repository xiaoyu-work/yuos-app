// SPDX-License-Identifier: GPL-3.0-only

pub async fn list() -> Result<cosmic_randr_shell::List, cosmic_randr_shell::Error> {
    let response = yuos_sdk::yu_call_json_async_with_binary(
        "/usr/local/bin/yu",
        "settings",
        "display",
        ["__display", "status"],
    )
    .await
    .map_err(|error| cosmic_randr_shell::Error::Spawn(std::io::Error::other(error.to_string())))?;

    parse_display_list(&response)
}

pub fn parse_display_list(
    response: &serde_json::Value,
) -> Result<cosmic_randr_shell::List, cosmic_randr_shell::Error> {
    if let Some(kdl) = response["kdl"]
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 1024 * 1024)
    {
        let document = kdl
            .parse::<kdl::KdlDocument>()
            .map_err(cosmic_randr_shell::Error::Kdl)?;
        return cosmic_randr_shell::List::try_from(document).map_err(|error| {
            cosmic_randr_shell::Error::Spawn(std::io::Error::other(format!(
                "OS display metadata is invalid: {:?}",
                error.errors
            )))
        });
    }

    if let Some(outputs) = response["outputs"].as_array() {
        let mut randr = cosmic_randr_shell::List::default();
        for (index, item) in outputs.iter().enumerate() {
            let name = item["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Display-{}", index + 1));
            let width = item["width"]
                .as_u64()
                .or_else(|| item["width"].as_f64().map(|v| v.round() as u64))
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| v > 0)
                .unwrap_or(1920);
            let height = item["height"]
                .as_u64()
                .or_else(|| item["height"].as_f64().map(|v| v.round() as u64))
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| v > 0)
                .unwrap_or(1080);
            let raw_refresh = item["refresh"]
                .as_f64()
                .or_else(|| item["refresh_rate"].as_f64())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(60.0);
            let refresh_rate = if raw_refresh < 1000.0 {
                (raw_refresh * 1000.0).round() as u32
            } else {
                raw_refresh.round() as u32
            };
            let x = item["x"]
                .as_i64()
                .or_else(|| item["x"].as_f64().map(|v| v.round() as i64))
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);
            let y = item["y"]
                .as_i64()
                .or_else(|| item["y"].as_f64().map(|v| v.round() as i64))
                .and_then(|v| i32::try_from(v).ok())
                .unwrap_or(0);
            let scale = item["scale"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(1.0);
            let enabled = item["enabled"].as_bool().unwrap_or(true);
            let mode = randr.modes.insert(cosmic_randr_shell::Mode {
                size: (width, height),
                refresh_rate,
                preferred: true,
            });
            randr.outputs.insert(cosmic_randr_shell::Output {
                name: name.clone(),
                enabled,
                make: None,
                model: item["model"].as_str().unwrap_or(&name).to_owned(),
                serial_number: item["serial_number"].as_str().unwrap_or("").to_owned(),
                mirroring: None,
                physical: (1, 1),
                position: (x, y),
                scale,
                transform: Some(cosmic_randr_shell::Transform::Normal),
                modes: vec![mode],
                current: Some(mode),
                adaptive_sync: None,
                adaptive_sync_availability: None,
                xwayland_primary: None,
            });
        }
        return Ok(randr);
    }

    Err(cosmic_randr_shell::Error::Spawn(std::io::Error::other(
        "OS display metadata is unavailable or oversized",
    )))
}

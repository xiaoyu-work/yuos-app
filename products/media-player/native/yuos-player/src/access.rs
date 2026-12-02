// SPDX-License-Identifier: GPL-3.0-only

use std::io::Read;
use std::path::Path;
use std::time::Duration;

pub(crate) async fn choose(title: String) -> Result<Option<url::Url>, String> {
    let mut random = [0;16];
    std::fs::File::open("/dev/urandom").and_then(|mut source|source.read_exact(&mut random))
        .map_err(|error|error.to_string())?;
    let id = random.iter().map(|byte|format!("{byte:02x}")).collect::<String>();
    let mut action = "open";
    loop {
        let params = if action == "open" {
            serde_json::json!({"request_id":id,"title":title,"modal":true})
        } else { serde_json::json!({"request_id":id}) };
        let response = tokio::task::spawn_blocking(move || {
            yuos_sdk::yu_call_json_with_stdin("file-picker", action,
                ["__gui-file-picker", action, "--request-stdin"], params.to_string().as_bytes())
        }).await.map_err(|error|error.to_string())?.map_err(|error|error.to_string())?;
        if response["version"]!=1 || response["request_id"]!=id {
            return Err("OS file picker returned another request's result".into());
        }
        match response["status"].as_str() {
            Some("pending") => {
                action = "status";
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Some("cancelled") => return Ok(None),
            Some("selected") => {
                let uri = response["uri"].as_str().ok_or("OS file picker omitted its metadata URI")?;
                let uri = url::Url::parse(uri).map_err(|error|error.to_string())?;
                let path = uri.to_file_path().map_err(|_|"OS file picker returned a non-local URI")?;
                if !path.is_absolute() { return Err("OS file picker returned a relative path".into()); }
                return Ok(Some(uri));
            }
            Some("failed") => return Err(response["error"].as_str().unwrap_or("OS file picker failed").into()),
            Some("cleanup_pending") => return Err("OS file picker cleanup is unconfirmed; do not replay".into()),
            _ => return Err("OS file picker returned an invalid state".into()),
        }
    }
}

pub(crate) fn read(_url: &url::Url) -> Result<(), String> {
    Ok(())
}

pub(crate) fn save_png(
    image: &image::DynamicImage,
    output: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    image.save_with_format(output, image::ImageFormat::Png)?;
    Ok(())
}

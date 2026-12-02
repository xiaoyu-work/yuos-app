//! Store's compiled-in package commands and desktop activation.

use std::io::{self, Write};
use std::process::{Command, Stdio};
use serde_json::{Value, json};

const BACKEND: &str = include_str!("../catalog_backend.py");
const BRIDGE: &str = include_str!("../product_bridge.py");

/// The Yu App catalog is Yu OS's own service; package queries run the
/// compiled-in `pkg` backend, which reads APT directly as the user.
pub fn query(operation: &str, arguments: Value) -> io::Result<Value> {
    if operation == "store" {
        return yuos_sdk::yu_call_json("package", "query", ["__package_query", "store"])
            .map_err(|error| io::Error::other(error.to_string()));
    }
    let backend = serde_json::to_string(BACKEND)?;
    let bridge = serde_json::to_string(BRIDGE)?;
    let mut child = Command::new("/usr/bin/python3")
        .args(["-I", "-c", &format!(
            "import sys,os,json,types\n\
             sys.path[:0] = ['/usr/lib/yuos/python']\n\
             os.environ['YUOS_BIN'] = '/usr/local/bin/yu'\n\
             os.environ['YUOS_KERNEL_BIN'] = '/usr/local/bin/yu'\n\
             backend = types.ModuleType('store_catalog')\n\
             backend.__file__ = '/usr/lib/yuos/apps/yuos-store/embedded.py'\n\
             exec(compile({backend}, '<store-catalog>', 'exec'), backend.__dict__)\n\
             exec(compile({bridge}, '<store-bridge>', 'exec'))\n"
        )])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn()?;
    let request = serde_json::to_vec(&json!({"operation": operation, "arguments": arguments}))?;
    let input = child.stdin.take().expect("piped input");
    let (output, written) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || {
            let mut input = input;
            input.write_all(&request)
        });
        let output = child.wait_with_output();
        let written = writer.join().unwrap_or_else(|_| Err(io::Error::other("input writer panicked")));
        (output, written)
    });
    let output = output?;
    let value: Value = serde_json::from_slice(&output.stdout).map_err(|error| {
        io::Error::other(format!("Store helper: {error}: {}", String::from_utf8_lossy(&output.stderr)))
    })?;
    if !output.status.success() {
        return Err(io::Error::other(value["error"].as_str().unwrap_or("Store helper failed")));
    }
    written?;
    Ok(value)
}

pub(crate) fn yuos_app_package(name: &str) -> bool {
    name.starts_with("yuos-cap-")
        || name.starts_with("yuos-app-")
            && !name.starts_with("yuos-app-python-")
            && name != "yuos-app-support"
}

/// Open the Store through its desktop entry, optionally at one package.
pub fn open(name: Option<&str>) -> io::Result<()> {
    let mut command = Command::new("gtk4-launch");
    command.arg("com.yuos.Store");
    if let Some(name) = name {
        command.arg(format!("apt://{name}"));
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_string()));
    }
    Ok(())
}

pub fn valid_package_name(name: &str) -> bool {
    name.len() <= 255 && regex::Regex::new(r"^[a-z0-9][a-z0-9+.-]*(?::[a-z0-9][a-z0-9-]*)?$")
        .expect("static package pattern").is_match(name)
}

#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/test/unit/product.rs"));
}

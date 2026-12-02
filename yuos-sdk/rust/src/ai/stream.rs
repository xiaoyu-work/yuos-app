use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Output, Stdio},
};

use serde_json::Value;

use super::{
    chat_wire_reply, encode_chat_request, structured_chat_request, AiError, AiResponse, ChatOpts,
};

const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;

/// Stream text from the configured model and return its final response.
pub fn chat_stream(
    prompt: &str,
    opts: ChatOpts,
    mut on_chunk: impl FnMut(&str),
) -> Result<AiResponse, AiError> {
    if prompt.trim().is_empty() {
        return Err(AiError::InvalidArg("chat: prompt must be non-empty".into()));
    }
    let request = structured_chat_request(prompt, opts)?;
    let payload = encode_chat_request(&request)?;

    let binary = std::env::var_os("YUOS_KERNEL_BIN").unwrap_or_else(|| "yu".into());
    let mut child = Command::new(binary)
        .args(["--wire=1", "ai", "chat", "--request-stdin", "--stream"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(unavailable)?;
    let mut stdin = child.stdin.take().expect("piped chat stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("piped chat stdout"));
    let mut process = KillOnDrop(child);
    if let Err(error) = stdin.write_all(&payload) {
        if error.kind() != std::io::ErrorKind::BrokenPipe {
            return Err(unavailable(error));
        }
    }
    drop(stdin);

    let mut final_line = None;
    let mut frame = Vec::new();
    loop {
        frame.clear();
        if (&mut stdout)
            .take((MAX_LINE_BYTES + 1) as u64)
            .read_until(b'\n', &mut frame)
            .map_err(unavailable)?
            == 0
        {
            break;
        }
        if final_line.is_some() || frame.len() > MAX_LINE_BYTES || !frame.ends_with(b"\n") {
            return Err(unavailable("invalid App chat stream framing"));
        }
        let record: Value = serde_json::from_slice(&frame).map_err(unavailable)?;
        if record.get("event").is_some() {
            crate::generated::validate_ai_chat_delta(&record).map_err(unavailable)?;
            on_chunk(record["text"].as_str().expect("validated chat delta text"));
        } else {
            crate::generated::validate_envelope(&record).map_err(unavailable)?;
            final_line = Some(std::mem::take(&mut frame));
        }
    }
    let stdout =
        final_line.ok_or_else(|| unavailable("App chat stream ended without a final response"))?;
    let status = process.0.wait().map_err(unavailable)?;
    chat_wire_reply(crate::decode_wire_response(
        "ai",
        "chat",
        Output {
            status,
            stdout,
            stderr: Vec::new(),
        },
    ))
}

fn unavailable(error: impl std::fmt::Display) -> AiError {
    AiError::Unavailable(error.to_string())
}

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}
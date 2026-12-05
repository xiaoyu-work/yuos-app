use std::{
    error::Error,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    process::{Command, Stdio},
};

use yuos_sdk::ai::{self, AiChatRequest, ChatOpts};

const AGENT: &str = include_str!(concat!(env!("OUT_DIR"), "/terminal-agent.cjs"));

pub fn run_agent(arguments: impl Iterator<Item = std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let binary = std::env::current_exe()?;
    let directory = std::env::var_os("YUOS_AI_TMP")
        .map(PathBuf::from)
        .unwrap_or_else(|| super::cache_dir().join("yuos-ai"));
    crate::product::files::mkdir(super::path_str(&directory))?;
    let path = directory.join(format!("agent-{}.cjs", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    let script = AgentScript(path);
    file.write_all(AGENT.as_bytes())?;
    drop(file);
    let status = Command::new("node")
        .arg(&script.0)
        .args(arguments)
        .env("YUOS_TERMINAL_BIN", binary)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()?;
    if !status.success() {
        return Err(format!("Terminal agent exited with {status}").into());
    }
    Ok(())
}

struct AgentScript(PathBuf);

impl Drop for AgentScript {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.0) {
            eprintln!("Cannot remove Terminal agent script {}: {error}", self.0.display());
        }
    }
}

pub fn chat() -> Result<(), Box<dyn Error>> {
    let mut input = Vec::new();
    io::stdin().take(720 * 1024 + 1).read_to_end(&mut input)?;
    if input.len() > 720 * 1024 {
        return Err("Terminal AI request exceeds the SDK byte limit".into());
    }
    let request: AiChatRequest = serde_json::from_slice(&input)?;
    if request.origin != "external-content" {
        return Err("Terminal context must use external-content origin".into());
    }
    let mut options = ChatOpts::default().origin("external-content");
    if let Some(system) = request.system {
        options = options.system(system);
    }
    if let Some(tools) = request.tools {
        options = options.functions(tools);
    }
    if let Some(turns) = request.tool_turns {
        options = options.tool_turns(turns);
    }
    let mut stdout = io::stdout().lock();
    let mut write_error = None;
    let response = ai::chat_stream(&request.prompt, options, |text| {
        if write_error.is_none() {
            if let Err(error) = writeln!(stdout, "{}", serde_json::json!({"event": "text", "text": text}))
                .and_then(|()| stdout.flush())
            {
                write_error = Some(error);
            }
        }
    })?;
    if let Some(error) = write_error {
        return Err(error.into());
    }
    writeln!(stdout, "{}", serde_json::json!({"response": response}))?;
    stdout.flush()?;
    Ok(())
}

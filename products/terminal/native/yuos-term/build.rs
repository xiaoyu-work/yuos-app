use std::{env, fs, path::PathBuf, process::Command};
use xdgen::{App, Context, FluentString};

fn main() {
    println!("cargo:rerun-if-changed=agent/src");
    println!("cargo:rerun-if-changed=agent/package.json");
    println!("cargo:rerun-if-changed=agent/package-lock.json");
    println!("cargo:rerun-if-changed=i18n");
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-changed=target/xdgen");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let npm_cache = out.join("npm-cache");
    let status = Command::new("npm")
        .args(["ci", "--ignore-scripts", "--no-audit", "--no-fund"])
        .current_dir("agent")
        .env("npm_config_cache", &npm_cache)
        .status()
        .expect("Node.js and npm are required to build the Terminal agent");
    assert!(status.success(), "Terminal agent dependency installation failed");
    for script in ["check", "build"] {
        let status = Command::new("npm")
            .args(["run", script])
            .current_dir("agent")
            .env("npm_config_cache", &npm_cache)
            .status()
            .expect("failed to build Terminal agent");
        assert!(status.success(), "Terminal agent {script} failed");
    }
    fs::copy("agent/dist/cli.cjs", out.join("terminal-agent.cjs")).unwrap();
    let id = "com.yuos.Term";
    let ctx = Context::new("i18n", env::var("CARGO_PKG_NAME").unwrap()).unwrap();
    let app = App::new(FluentString("terminal-name"))
        .comment(FluentString("comment"))
        .keywords(FluentString("keywords"));
    let output = PathBuf::from("target/xdgen");
    fs::create_dir_all(&output).unwrap();
    fs::write(
        output.join(format!("{}.desktop", id)),
        app.expand_desktop(format!("res/{}.desktop", id), &ctx)
            .unwrap(),
    )
    .unwrap();
    fs::write(
        output.join(format!("{}.metainfo.xml", id)),
        app.expand_metainfo(format!("res/{}.metainfo.xml", id), &ctx)
            .unwrap(),
    )
    .unwrap();
}

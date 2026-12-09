//! The plugin in `plugin/` (D04) as the hosts read it: the Agent Plugins 1.0.0 manifest and `mcp.json`, the Cursor
//! manifest and the marketplace that lists it, and the skill. The CI's `plugin` job also validates the two Agent
//! Plugins files against the official schemas; this test holds what a schema can't: that every file names the version
//! being built, and that the command the plugin runs is one this binary answers.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const PACKAGE: &str = "@websublime/nonio";
const PLUGIN_SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";
const MCP_SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn json(rel: &str) -> Value {
    let path = repo().join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn keys(v: &Value) -> Vec<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}

/// Agent Plugins 1.0.0 §5.5: 1 to 64 of a-z, 0-9, `-` and `.`, starting and ending alphanumeric, no `--` or `..`.
fn portable_name(name: &str) -> bool {
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    (1..=64).contains(&name.len())
        && name.chars().all(|c| ok(c) || c == '-' || c == '.')
        && name.starts_with(ok)
        && name.ends_with(ok)
        && !name.contains("--")
        && !name.contains("..")
}

#[test]
fn the_manifest_is_agent_plugins_1_0_0_for_this_version() {
    let m = json("plugin/plugin.json");
    assert_eq!(m["$schema"], PLUGIN_SCHEMA);
    assert!(portable_name(m["name"].as_str().unwrap()));
    assert_eq!(m["name"], "nonio");
    assert_eq!(m["version"], VERSION);
    // The manifest is closed: anything else is reported and ignored, and the MCP servers may not be declared inline.
    let allowed = [
        "$schema",
        "name",
        "version",
        "description",
        "author",
        "homepage",
        "repository",
        "license",
        "keywords",
        "extensions",
    ];
    for k in keys(&m) {
        assert!(allowed.contains(&k), "plugin.json: {k} is not an Agent Plugins field");
    }
}

#[test]
fn mcp_json_starts_this_version_of_nonio_over_stdio() {
    let m = json("plugin/mcp.json");
    assert_eq!(m["$schema"], MCP_SCHEMA);
    assert_eq!(keys(&m), ["$schema", "mcpServers"]);
    let servers = m["mcpServers"].as_object().unwrap();
    assert_eq!(servers.keys().collect::<Vec<_>>(), ["nonio"]);
    let s = &servers["nonio"];
    for k in keys(s) {
        assert!(["type", "command", "args", "env", "cwd"].contains(&k), "mcp.json: {k} is not a stdio field");
    }
    assert_eq!(s["type"], "stdio");
    // The launcher (D34): an installed `nonio` of the plugin's version first, `npx` (D24) only without one. Codex,
    // Copilot and VS Code expand `${PLUGIN_ROOT}` to the installed plugin's folder (Codex 0.173 measured 2026-12-02).
    assert_eq!(s["command"], "node");
    assert_eq!(s["args"], serde_json::json!(["${PLUGIN_ROOT}/bin/nonio-mcp.mjs"]));
    assert!(repo().join("plugin/bin/nonio-mcp.mjs").is_file());
}

#[test]
fn the_launcher_falls_back_to_this_version_of_the_npm_package() {
    // The launcher reads the version from `plugin.json`, which knope bumps; the package it falls back to is ours.
    let text = std::fs::read_to_string(repo().join("plugin/bin/nonio-mcp.mjs")).unwrap();
    assert!(text.contains("join(here, '..', 'plugin.json')"), "the launcher no longer reads plugin.json");
    assert!(text.contains(&format!("`{PACKAGE}@${{version}}`")), "the launcher falls back to another package");
}

#[test]
fn the_cursor_manifest_matches_and_the_marketplace_lists_it() {
    let base = json("plugin/plugin.json");
    let cursor = json("plugin/.cursor-plugin/plugin.json");
    for k in ["name", "version", "author", "homepage", "repository", "license", "keywords"] {
        assert_eq!(cursor[k], base[k], ".cursor-plugin/plugin.json: {k} differs from plugin.json");
    }
    // Servers declared here override the portable `mcp.json` in Cursor: the launcher prefers an installed `nonio`,
    // since Cursor's sandbox can keep `npx` from fetching the package (2026-12-02).
    let server = &cursor["mcpServers"]["nonio"];
    assert_eq!(server["command"], "node");
    assert_eq!(server["args"], serde_json::json!(["${CURSOR_PLUGIN_ROOT}/bin/nonio-mcp.mjs"]));
    assert!(repo().join("plugin/bin/nonio-mcp.mjs").is_file());
    assert!(repo().join("plugin").join(cursor["logo"].as_str().unwrap()).is_file());

    let market = json(".cursor-plugin/marketplace.json");
    assert!(market["owner"]["name"].is_string());
    let plugins = market["plugins"].as_array().unwrap();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["name"], base["name"]);
    let source = plugins[0]["source"].as_str().unwrap();
    assert!(repo().join(source).join(".cursor-plugin/plugin.json").is_file());
    assert!(repo().join(source).join("plugin.json").is_file());
}

#[test]
fn the_claude_code_manifest_matches_and_starts_the_same_server() {
    // Claude Code reads only `.claude-plugin/plugin.json`, with its servers inline: with both manifests in the plugin,
    // Claude Code 2.1.334 ignored the root `plugin.json` and `mcp.json` (Q08, measured 2026-12-02).
    let base = json("plugin/plugin.json");
    let claude = json("plugin/.claude-plugin/plugin.json");
    for k in ["name", "version", "author", "homepage", "repository", "license", "keywords"] {
        assert_eq!(claude[k], base[k], ".claude-plugin/plugin.json: {k} differs from plugin.json");
    }
    // The same launcher as the other hosts, from Claude Code's own variable for the plugin's folder.
    let server = &claude["mcpServers"]["nonio"];
    assert_eq!(server["command"], "node");
    assert_eq!(server["args"], serde_json::json!(["${CLAUDE_PLUGIN_ROOT}/bin/nonio-mcp.mjs"]));

    // The repo is a Claude Code marketplace too; Codex and Copilot CLI also read this file.
    let market = json(".claude-plugin/marketplace.json");
    assert!(market["owner"]["name"].is_string());
    let plugins = market["plugins"].as_array().unwrap();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0]["name"], base["name"]);
    let source = plugins[0]["source"].as_str().unwrap();
    assert!(source.starts_with("./"), "Claude Code wants a relative source to start with ./");
    assert!(repo().join(source).join(".claude-plugin/plugin.json").is_file());
}

#[test]
fn the_skill_is_named_for_its_folder_and_names_this_version() {
    let text = std::fs::read_to_string(repo().join("plugin/skills/nonio/SKILL.md")).unwrap();
    let front = text.strip_prefix("---\n").and_then(|t| t.split_once("\n---\n")).map(|(f, _)| f).expect("frontmatter");
    let field = |k: &str| {
        front.lines().find_map(|l| l.strip_prefix(&format!("{k}: "))).unwrap_or_else(|| panic!("no {k}")).to_string()
    };
    assert_eq!(field("name"), "nonio");
    let description = field("description");
    assert!(!description.is_empty() && description.len() <= 1024);
    let mentions: Vec<&str> =
        text.match_indices(&format!("{PACKAGE}@")).map(|(i, _)| &text[i + PACKAGE.len() + 1..]).collect();
    assert!(!mentions.is_empty());
    for m in mentions {
        let named = m.strip_prefix(VERSION).filter(|rest| !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.'));
        assert!(named.is_some(), "SKILL.md names another version: {}", &m[..m.len().min(12)]);
    }
}

#[test]
fn the_version_the_skill_asks_for_is_what_the_binary_prints() {
    let out = Command::new(env!("CARGO_BIN_EXE_nonio")).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), format!("nonio {VERSION}"));
}

/// The launcher every host runs starts an installed `nonio` of the plugin's version, here the one this test built.
#[test]
fn the_launcher_starts_an_installed_nonio_of_this_version() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("no node: skipped");
        return;
    }
    let mut child = Command::new("node")
        .arg(repo().join("plugin/bin/nonio-mcp.mjs"))
        .env("NONIO_BIN", env!("CARGO_BIN_EXE_nonio"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{{"name":"t","version":"1"}}}}}}"#).unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let reply: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(reply["result"]["serverInfo"]["version"], VERSION, "{line}");
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let log = String::from_utf8_lossy(&out.stderr);
    assert!(log.contains(&format!("nonio launcher: starting {} ({VERSION})", env!("CARGO_BIN_EXE_nonio"))), "{log}");
}

/// Copilot CLI 1.0.119 starts the plugin's server in the plugin's folder (2026-12-03). The launcher says which folder
/// that is, so nonio asks for `repo` instead of taking the plugin for the person's project, whatever the host sets.
#[test]
fn started_by_the_launcher_in_the_plugin_folder_nonio_asks_for_the_repo() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("no node: skipped");
        return;
    }
    let plugin = repo().join("plugin");
    let mut cmd = Command::new("node");
    cmd.arg(plugin.join("bin/nonio-mcp.mjs")).current_dir(&plugin).env("NONIO_BIN", env!("CARGO_BIN_EXE_nonio"));
    for v in [
        "PLUGIN_ROOT",
        "CURSOR_PLUGIN_ROOT",
        "CLAUDE_PLUGIN_ROOT",
        "CLAUDE_PROJECT_DIR",
        "NONIO_HOST",
        "NONIO_PLUGIN_ROOT",
    ] {
        cmd.env_remove(v);
    }
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut read = || -> Value {
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"))
    };
    writeln!(stdin, r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{{"name":"copilot-cli","version":"1.0.119"}}}}}}"#).unwrap();
    read();
    writeln!(stdin, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#).unwrap();
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"nonio_open","arguments":{{}}}}}}"#
    )
    .unwrap();
    let r = read();
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("Pass `repo`"), "{r}");
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let log = String::from_utf8_lossy(&out.stderr);
    assert!(log.contains("client \"copilot-cli\" 1.0.119, as Copilot (asks in the chat)"), "{log}");
}

/// A host stops the plugin's server by signalling the launcher, which passes the signal on, and may keep stdin open
/// meanwhile. Both have to end: a launcher waiting on a nonio that never stops is a stale server per old chat.
#[cfg(unix)]
#[test]
fn a_signal_to_the_launcher_stops_it_and_nonio() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("no node: skipped");
        return;
    }
    for signal in ["TERM", "INT", "HUP"] {
        let mut child = Command::new("node")
            .arg(repo().join("plugin/bin/nonio-mcp.mjs"))
            .env("NONIO_BIN", env!("CARGO_BIN_EXE_nonio"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{{"name":"t","version":"1"}}}}}}"#).unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        assert!(line.contains("\"serverInfo\""), "{line}");
        assert!(Command::new("kill")
            .args([&format!("-{signal}"), &child.id().to_string()])
            .status()
            .unwrap()
            .success());
        let until = Instant::now() + Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let ended = child.try_wait().unwrap().is_some();
        // nonio held the launcher's stdout too: once it is closed, nonio has ended as well.
        let mut rest = String::new();
        let closed = ended && std::io::Read::read_to_string(&mut stdout, &mut rest).is_ok();
        let _ = child.kill();
        assert!(ended && closed, "SIG{signal} left the launcher or nonio running");
        drop(stdin);
    }
}

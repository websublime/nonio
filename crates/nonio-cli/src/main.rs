//! The nonio command.
//!   nonio mcp           run as an MCP server over stdio (the agent starts it; D29)
//!   nonio export <map>  check a context or container map and print it as a C4 model (D36)
//!   nonio roots [update [<id>]]  list the other repos declared in .nonio/roots.json, or clone and fetch them (D20)
//! Options: --repo <dir> (default: the host's project folder, else the current one unless it is the plugin's own)
//!          --port <n> (default 4317)
//!          --format structurizr|mermaid-c4 (export; default structurizr)
//!
//! Maps are made by the agent's own model, through the MCP server; the command line only exports them.

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use nonio_core::export::{export, ExportFormat};
use nonio_server::channel::{Channel, ChannelOptions, PORT};
use nonio_server::server::Viewer;
use rmcp::ServiceExt;

/// The viewer as built in `viewer/dist` when this binary was compiled. A build without it still runs; its pages say
/// how to build the viewer.
#[derive(rust_embed::RustEmbed)]
#[folder = "../../viewer/dist"]
#[allow_missing = true]
struct Built;

fn viewer() -> Viewer {
    Viewer::Files(Arc::new(|rel: &str| Built::get(rel).map(|f| f.data)))
}

const HELP: &str = "nonio: interactive maps of how your code works, checked against the code.

  nonio mcp           run as an MCP server over stdio (your agent starts it)
  nonio export <map>  check a context or container map and print it as a C4 model: Structurizr DSL,
                      or Mermaid C4 with --format mermaid-c4. <map> is a map file, or the
                      id of a map in .nonio/maps
  nonio roots         list the other repos this one's maps can read (.nonio/roots.json)
  nonio roots update [<id>]
                      clone, or fetch again, the roots declared with only a remote

Options: --repo <dir>  --port <n>  --format structurizr|mermaid-c4
Add it to your agent, for example:  claude mcp add --scope user nonio -- nonio mcp";

struct Args {
    command: Option<String>,
    target: Option<String>,
    id: Option<String>,
    format: Option<String>,
    repo: Option<PathBuf>,
    port: u16,
    help: bool,
    version: bool,
}

fn parse_args(argv: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        command: None,
        target: None,
        id: None,
        format: None,
        repo: None,
        port: PORT,
        help: false,
        version: false,
    };
    let mut it = argv.into_iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "-h" | "--help" => a.help = true,
            "-V" | "--version" => a.version = true,
            "--repo" => a.repo = Some(it.next().ok_or("--repo needs a folder")?.into()),
            "--port" => {
                let p = it.next().ok_or("--port needs a number")?;
                a.port = p.parse().map_err(|_| format!("Not a port: {p}"))?;
            }
            "--format" => a.format = Some(it.next().ok_or("--format needs structurizr or mermaid-c4")?),
            _ if x.starts_with('-') => return Err(format!("Unknown option {x}")),
            _ if a.command.is_none() => a.command = Some(x),
            _ if a.command.as_deref() == Some("export") && a.target.is_none() => a.target = Some(x),
            _ if a.command.as_deref() == Some("roots") && a.target.is_none() => a.target = Some(x),
            _ if a.command.as_deref() == Some("roots") && a.target.as_deref() == Some("update") && a.id.is_none() => {
                a.id = Some(x)
            }
            _ => return Err(format!("Unexpected {x}")),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    if args.version {
        println!("nonio {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    match args.command.as_deref() {
        Some("mcp") if !args.help => run_mcp(args),
        Some("export") if !args.help => run_export(args),
        Some("roots") if !args.help => run_roots(args),
        Some(other) if !args.help => {
            eprintln!("Unknown command {other}.\n\n{HELP}");
            ExitCode::from(2)
        }
        _ => {
            // Started by an MCP client without `mcp` (stdin is a pipe): say so where its logs show it, not on stdout.
            if !args.help && !std::io::stdin().is_terminal() {
                eprintln!("nonio was started with no command. To run it as an MCP server, add `mcp`:\n  nonio mcp");
                return ExitCode::from(1);
            }
            println!("{HELP}");
            ExitCode::SUCCESS
        }
    }
}

fn run_export(args: Args) -> ExitCode {
    let fail = |e: String, code: u8| {
        eprintln!("nonio export: {e}");
        ExitCode::from(code)
    };
    let Some(target) = args.target else { return fail(format!("name the map to export.\n\n{HELP}"), 2) };
    let format = match args.format.as_deref().map(ExportFormat::parse) {
        None => ExportFormat::Structurizr,
        Some(Some(f)) => f,
        Some(None) => return fail("--format is structurizr or mermaid-c4".into(), 2),
    };
    let root = args.repo.or_else(|| std::env::current_dir().ok()).unwrap_or_else(|| PathBuf::from("."));
    let path = PathBuf::from(&target);
    let path = if path.is_file() { path } else { root.join(".nonio/maps").join(format!("{target}.json")) };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return fail(format!("can't read {}: {e}", path.display()), 1),
    };
    let value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => return fail(format!("{} is not JSON: {e}", path.display()), 1),
    };
    // A map saved by nonio keeps the map under `map`, beside what the server adds.
    let value = if value.get("meta").is_some() { value.get("map").cloned().unwrap_or(value) } else { value };
    let map = match nonio_core::parse_map(&value) {
        Ok(m) => m,
        Err(problems) => return fail(format!("{} is not a valid map:\n{}", path.display(), problems.join("\n")), 1),
    };
    let report = match nonio_server::maker::check_map(&map, &root) {
        Ok(r) => r,
        Err(e) => return fail(format!("the check failed: {e:?}"), 1),
    };
    match export(&map, &report, format) {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(e.to_string(), 1),
    }
}

fn run_roots(args: Args) -> ExitCode {
    use nonio_core::roots::{load_roots, root_states, update_root, Updated, ROOTS_FILE};
    let fail = |e: String, code: u8| {
        eprintln!("nonio roots: {e}");
        ExitCode::from(code)
    };
    let update = match args.target.as_deref() {
        None | Some("list") => false,
        Some("update") => true,
        Some(other) => return fail(format!("unknown subcommand {other}: use list or update"), 2),
    };
    let home = args.repo.or_else(|| std::env::current_dir().ok()).unwrap_or_else(|| PathBuf::from("."));
    let roots = match load_roots(&home) {
        Ok(r) => r,
        Err(problems) => return fail(problems.join("\n"), 1),
    };
    if roots.is_empty() {
        println!("No other roots: maps read only this repo. Declare others in {ROOTS_FILE}.");
        return ExitCode::SUCCESS;
    }
    if let Some(id) = &args.id {
        if !roots.iter().any(|r| &r.id == id) {
            return fail(format!("{ROOTS_FILE} has no root \"{id}\""), 1);
        }
    }
    let mut failed = false;
    if update {
        for r in roots.iter().filter(|r| args.id.as_ref().is_none_or(|id| &r.id == id)) {
            match update_root(&home, r) {
                Ok(Updated::Fetched(c)) => println!("{}: at {}", r.id, &c[..c.len().min(12)]),
                Ok(Updated::ReadAsIs) => println!("{}: your clone, read as it is (nonio doesn't fetch it)", r.id),
                Err(e) => {
                    failed = true;
                    eprintln!("{}: {e}", r.id);
                }
            }
        }
    } else {
        for s in root_states(&home, &roots) {
            let how = if s.cloned_by_nonio { "cloned by nonio" } else { "your clone" };
            let at = match (&s.problem, &s.commit) {
                (Some(p), _) => {
                    failed = true;
                    p.clone()
                }
                (None, Some(c)) => format!("at {}", &c[..c.len().min(12)]),
                (None, None) => "not a git repo".to_string(),
            };
            println!("{}  {}  ({how})  {at}", s.id, s.dir.display());
        }
    }
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn run_mcp(args: Args) -> ExitCode {
    let parent = parent_id();
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("nonio: {e}");
            return ExitCode::from(1);
        }
    };
    let code = rt.block_on(async move {
        // stdout carries the protocol; nothing else may be written there.
        let given = args.repo.or_else(|| std::env::var_os("CLAUDE_PROJECT_DIR").map(PathBuf::from));
        let cwd = std::env::current_dir().ok();
        let in_plugin = given.is_none() && cwd.as_deref().is_some_and(is_plugin_root);
        let root = given.or(cwd).unwrap_or_else(|| PathBuf::from("."));
        let mut o = ChannelOptions::new(root);
        o.root_is_not_a_repo = in_plugin;
        o.port = args.port;
        o.viewer = Some(viewer());
        let channel = Channel::new(o);
        // Both stop nonio at any point, also before the agent has finished connecting.
        let stop = stop_signal();
        let orphaned = parent_gone(parent);
        tokio::pin!(stop, orphaned);
        let served = tokio::select! {
            s = channel.clone().serve(rmcp::transport::stdio()) => s,
            _ = &mut stop => return ExitCode::SUCCESS,
            _ = &mut orphaned => return ExitCode::SUCCESS,
        };
        let service = match served {
            Ok(s) => s,
            Err(e) => {
                eprintln!("nonio: the MCP connection failed: {e}");
                return ExitCode::from(1);
            }
        };
        let ct = service.cancellation_token();
        tokio::select! {
            _ = service.waiting() => {}
            _ = stop => ct.cancel(),
            _ = orphaned => ct.cancel(),
        }
        channel.close().await;
        ExitCode::SUCCESS
    });
    // Tokio reads stdin on a blocking thread that can't be cancelled, and dropping the runtime waits for it. Stopped by
    // a signal while the host keeps stdin open, nonio would wait there forever: stale servers, one per old chat
    // (reported from VS Code, 2026-12-09). So don't wait for it.
    rt.shutdown_timeout(Duration::from_millis(500));
    code
}

fn parent_id() -> Option<u32> {
    #[cfg(unix)]
    {
        Some(std::os::unix::process::parent_id())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Ends when the process that started nonio (`first`, read as nonio starts) has gone: the host or the plugin's
/// launcher killed without a word, so no signal came and stdin may never close. An orphan is adopted by another
/// process, so the parent's id changes. Never ends where the parent can't be read.
async fn parent_gone(first: Option<u32>) {
    let Some(first) = first else { return std::future::pending().await };
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if parent_id() != Some(first) {
            eprintln!("nonio: the process that started nonio has gone; stopping");
            return;
        }
    }
}

/// The variables that name the folder of the plugin nonio was started from: Agent Plugins' own, the names Cursor and
/// Claude Code use, and the one the plugin's launcher sets itself, since a host need not set any (Copilot CLI 1.0.119
/// starts the server in the plugin's folder, 2026-12-03). That folder is not the person's project.
const PLUGIN_ROOT_VARS: [&str; 4] = ["NONIO_PLUGIN_ROOT", "PLUGIN_ROOT", "CURSOR_PLUGIN_ROOT", "CLAUDE_PLUGIN_ROOT"];

fn is_plugin_root(dir: &std::path::Path) -> bool {
    let Ok(dir) = std::fs::canonicalize(dir) else { return false };
    PLUGIN_ROOT_VARS.iter().filter_map(std::env::var_os).any(|v| std::fs::canonicalize(v).is_ok_and(|p| p == dir))
}

async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
mod tests {
    use super::Built;

    /// Everything in `viewer/dist` ends up in the binary, so the viewer's build must leave its source maps out.
    #[test]
    fn carries_no_source_maps() {
        let maps: Vec<_> = Built::iter().filter(|f| f.ends_with(".map")).collect();
        assert!(maps.is_empty(), "{maps:?}");
    }
}

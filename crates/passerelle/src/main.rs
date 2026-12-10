//! `passerelle`: CLI and daemon for Claude Passerelle.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use passerelle_core::config::Settings;
use passerelle_core::paths::Paths;
use passerelle_core::state::AppState;
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "passerelle",
    version,
    about = "Use any model in Claude Code, without giving up native Claude"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the proxy and the control socket in the foreground.
    Serve,
    /// Print the daemon state (proxy, hosts, tiers, integration).
    State,
    /// Install the binary, the user service and the Claude Code integration.
    Install {
        #[arg(long)]
        no_service: bool,
        #[arg(long)]
        settings_only: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        listen: Option<String>,
    },
    /// Remove the Claude Code integration and the user service.
    Uninstall {
        #[arg(long)]
        settings_only: bool,
    },
    /// Run diagnostics and print the report.
    Doctor,
    /// Print the end of the journal (daemon by default, or the app's).
    Logs {
        /// The app's journal (window, UI errors) instead of the daemon's.
        #[arg(long)]
        app: bool,
        /// Only warnings and errors.
        #[arg(long, short)]
        errors: bool,
        /// How many lines.
        #[arg(long, short = 'n', default_value_t = 200)]
        lines: usize,
        /// Keep printing new lines as they come.
        #[arg(long, short)]
        follow: bool,
        /// Print the journal folder and exit.
        #[arg(long)]
        path: bool,
    },
    /// Print the effective settings and the file paths.
    Settings,
    /// Print the paths only.
    Paths,
    /// Proxy status (health endpoint).
    Proxy {
        #[command(subcommand)]
        cmd: ProxyCmd,
    },
    /// Control the background service (systemd on Linux, launchd on macOS,
    /// the session start on Windows).
    Service {
        #[command(subcommand)]
        cmd: ServiceCmd,
    },
    /// Send a raw control method and print the JSON result.
    Call {
        method: String,
        #[arg(default_value = "{}")]
        params: String,
    },
    /// Manage provider hosts.
    Hosts {
        #[command(subcommand)]
        cmd: HostsCmd,
    },
    /// List the provider model catalog.
    Models {
        #[arg(long)]
        free: bool,
        #[arg(long)]
        tools: bool,
        #[arg(long)]
        query: Option<String>,
        /// Show every checkpoint; by default only the newest of each family.
        #[arg(long)]
        all: bool,
    },
    /// Inspect or apply the Claude Code `/model` projection.
    Picker {
        #[command(subcommand)]
        cmd: PickerCmd,
    },
    /// Inspect or change the Haiku/Sonnet/Opus/Fable routing rules.
    Tiers {
        #[command(subcommand)]
        cmd: TiersCmd,
    },
    /// Connect an OAuth host.
    Auth {
        #[command(subcommand)]
        cmd: AuthCmd,
    },
    /// The passerelle mod for Claude Code, which helps third-party models.
    Mod {
        #[command(subcommand)]
        cmd: ModCmd,
    },
}

#[derive(Subcommand)]
enum ModCmd {
    /// Show whether the mod is installed, enabled and up to date.
    Status,
    /// Install the mod into Claude Code (user scope).
    Install,
    /// Remove the mod from Claude Code.
    Uninstall,
    /// Turn the GUI's offer to install the mod on or off.
    Prompt {
        #[arg(value_parser = clap::builder::BoolishValueParser::new())]
        enabled: bool,
    },
}

#[derive(Subcommand)]
enum AuthCmd {
    /// Sign an OpenAI host in with ChatGPT (Codex PKCE flow).
    Openai {
        #[arg(long)]
        host_id: String,
    },
    /// Sign a Copilot host in with a GitHub device login.
    Copilot {
        #[arg(long)]
        host_id: String,
    },
    /// Sign a Grok host in with an x.ai device login.
    Grok {
        #[arg(long)]
        host_id: String,
    },
    /// Sign a CodeBuddy host in through the browser.
    CodeBuddy {
        #[arg(long)]
        host_id: String,
    },
    /// Adopt the session the official Grok CLI already stored.
    GrokImport {
        #[arg(long)]
        host_id: String,
    },
    /// Adopt the session the OpenAI Codex CLI already stored.
    OpenaiImport {
        #[arg(long)]
        host_id: String,
    },
    /// Adopt the session the Antigravity CLI already stored.
    Antigravity {
        #[arg(long)]
        host_id: String,
    },
    /// Adopt the session the Gemini CLI already stored.
    Gemini {
        #[arg(long)]
        host_id: String,
    },
    /// Adopt the sign-in the Mistral Vibe CLI already stored (its API key, or
    /// its OIDC session when there is no key).
    MistralImport {
        #[arg(long)]
        host_id: String,
    },
    /// Adopt the OpenCode account the CLI already signed in (Zen and Go).
    OpencodeImport {
        #[arg(long)]
        host_id: String,
    },
}

#[derive(Subcommand)]
enum HostsCmd {
    List,
    Add {
        #[arg(default_value = "custom_openai")]
        kind: String,
        #[arg(default_value = "")]
        label: String,
        #[arg(long)]
        api_key: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
        /// Built-in provider key ("groq", "zai", "deepseek", …).
        #[arg(long)]
        preset: Option<String>,
    },
    Remove {
        id: String,
    },
    Sync {
        id: Option<String>,
    },
}

#[derive(Subcommand)]
enum PickerCmd {
    Get,
    Preview,
    Apply,
}

#[derive(Subcommand)]
enum TiersCmd {
    Get,
    Set {
        tier: String,
        /// ModelRef key, e.g. `or-1/deepseek/deepseek-v3.2:free`.
        target: String,
    },
    Native {
        tier: String,
    },
}

#[derive(Subcommand)]
enum ProxyCmd {
    Status,
}

#[derive(Subcommand)]
enum ServiceCmd {
    Start,
    Stop,
    Restart,
    Status,
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("passerelle: {e:#}");
        std::process::exit(1);
    }
}

async fn print_logs(
    paths: &Paths,
    app: bool,
    errors: bool,
    lines: usize,
    follow: bool,
    path: bool,
) -> Result<()> {
    use passerelle_core::logs::{self, Component};
    if path {
        println!("{}", paths.logs_dir().display());
        return Ok(());
    }
    let component = if app {
        Component::App
    } else {
        Component::Daemon
    };
    let file = logs::file(paths, component);
    if !file.exists() {
        println!("No journal yet at {}", file.display());
        return Ok(());
    }
    for line in logs::tail(paths, component, lines, errors) {
        println!("{line}");
    }
    if !follow {
        return Ok(());
    }
    // Follow: print what is appended, and start over when the file rolls.
    let mut seen = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let len = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
        if len < seen {
            seen = 0;
        }
        if len > seen {
            let bytes = std::fs::read(&file).unwrap_or_default();
            let fresh =
                String::from_utf8_lossy(&bytes[seen as usize..bytes.len().min(len as usize)])
                    .to_string();
            for line in fresh.lines() {
                if !errors || line.contains(" WARN ") || line.contains(" ERROR ") {
                    println!("{line}");
                }
            }
            seen = len;
        }
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    let paths = Paths::from_env();
    // The daemon keeps a journal in the state folder; a one-off command only
    // talks to the terminal.
    if matches!(cli.cmd, Cmd::Serve) {
        passerelle_core::logs::init(&paths, passerelle_core::logs::Component::Daemon, true);
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(
                EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
            )
            .with_target(false)
            .init();
    }

    match cli.cmd {
        Cmd::Serve => {
            let result = async {
                let config = Settings::load(&paths.config_file())?;
                passerelle_core::daemon::run(paths, config).await
            }
            .await;
            // Why the daemon stopped belongs in its journal, not only on a
            // terminal nobody watches.
            if let Err(e) = &result {
                tracing::error!("daemon stopped: {e:#}");
            }
            result
        }
        Cmd::Logs {
            app,
            errors,
            lines,
            follow,
            path,
        } => print_logs(&paths, app, errors, lines, follow, path).await,
        Cmd::State => {
            let out = passerelle_core::control::call(&paths, "state", json!({})).await?;
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        }
        Cmd::Install {
            no_service,
            settings_only,
            dry_run,
            listen,
        } => {
            let mut config = Settings::load(&paths.config_file())?;
            let opts = passerelle_core::install::InstallOptions {
                no_service,
                settings_only,
                dry_run,
                listen,
            };
            let out = passerelle_core::install::install(&paths, &mut config, &opts).await?;
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        }
        Cmd::Uninstall { settings_only } => {
            let config = Settings::load(&paths.config_file())?;
            let opts = passerelle_core::install::InstallOptions {
                settings_only,
                ..Default::default()
            };
            let out = passerelle_core::install::uninstall(&paths, &config, &opts).await?;
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        }
        Cmd::Doctor => {
            let config = Settings::load(&paths.config_file())?;
            let state = Arc::new(RwLock::new(AppState::load(paths.clone(), config)?));
            let out = passerelle_core::doctor::run(state).await?;
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        }
        Cmd::Settings => {
            let config = Settings::load(&paths.config_file())?;
            let out = json!({
                "paths": {
                    "config": paths.config.display().to_string(),
                    "config_file": paths.config_file().display().to_string(),
                    "state": paths.state.display().to_string(),
                    "claude_config": paths.claude_config.display().to_string(),
                    "claude_settings": paths.claude_settings_file().display().to_string(),
                },
                "config": config,
            });
            println!("{}", serde_json::to_string_pretty(&out)?);
            Ok(())
        }
        Cmd::Paths => {
            println!("config:  {}", paths.config.display());
            println!("state:   {}", paths.state.display());
            println!("claude:  {}", paths.claude_config.display());
            println!("settings:{}", paths.claude_settings_file().display());
            Ok(())
        }
        Cmd::Proxy { cmd } => match cmd {
            ProxyCmd::Status => {
                let config = Settings::load(&paths.config_file())?;
                let url = format!("{}/passerelle/health", config.base_url());
                let resp = reqwest::Client::new()
                    .get(&url)
                    .timeout(std::time::Duration::from_secs(2))
                    .send()
                    .await
                    .with_context(|| format!("proxy unreachable at {url}"))?;
                let status = resp.status();
                let text = resp.text().await.unwrap_or_default();
                println!("{status} {text}");
                Ok(())
            }
        },
        Cmd::Service { cmd } => {
            use passerelle_core::service;
            match cmd {
                ServiceCmd::Start => service::start(&paths)?,
                ServiceCmd::Stop => service::stop(&paths)?,
                ServiceCmd::Restart => service::restart(&paths)?,
                ServiceCmd::Status => {
                    let state = service::status(&paths);
                    println!("{}", state.detail);
                    if !state.running {
                        std::process::exit(3);
                    }
                }
            }
            Ok(())
        }
        Cmd::Mod { cmd } => {
            use passerelle_core::claude_mod;
            let config = Settings::load(&paths.config_file())?;
            let out = match cmd {
                ModCmd::Status => serde_json::to_value(claude_mod::status(&paths, &config)?)?,
                ModCmd::Install => claude_mod::install(&paths, &config)?,
                ModCmd::Uninstall => {
                    let cli = claude_mod::find_cli(&paths);
                    claude_mod::uninstall(&paths, &config, cli.as_deref())?
                }
                // Through the daemon when it runs, so its copy of the settings stays current.
                ModCmd::Prompt { enabled } => match passerelle_core::control::call(
                    &paths,
                    "mod.prompt",
                    json!({"enabled": enabled}),
                )
                .await
                {
                    Ok(out) => out,
                    Err(_) => {
                        let mut config = config;
                        config.claude_mod.prompt = enabled;
                        config.save(&paths.config_file())?;
                        json!({"prompt": enabled})
                    }
                },
            };
            print_json(&out)
        }
        Cmd::Call { method, params } => {
            let params: Value = serde_json::from_str(&params).context("parse params JSON")?;
            let out = passerelle_core::control::call(&paths, &method, params).await?;
            print_json(&out)
        }
        Cmd::Hosts { cmd } => match cmd {
            HostsCmd::List => {
                let out = passerelle_core::control::call(&paths, "hosts.list", json!({})).await?;
                print_json(&out)
            }
            HostsCmd::Add {
                kind,
                label,
                api_key,
                base_url,
                preset,
            } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "hosts.add",
                    json!({
                        "kind": kind,
                        "label": label,
                        "api_key": api_key,
                        "base_url": base_url,
                        "preset": preset,
                    }),
                )
                .await?;
                print_json(&out)
            }
            HostsCmd::Remove { id } => {
                let out = passerelle_core::control::call(&paths, "hosts.remove", json!({"id": id}))
                    .await?;
                print_json(&out)
            }
            HostsCmd::Sync { id } => {
                let out = passerelle_core::control::call(&paths, "catalog.sync", json!({"id": id}))
                    .await?;
                print_json(&out)
            }
        },
        Cmd::Models {
            free,
            tools,
            query,
            all,
        } => {
            let out = passerelle_core::control::call(
                &paths,
                "catalog.list",
                json!({
                    "free": free,
                    "tools": tools,
                    "query": query,
                    "latest": if all { "all" } else { "latest" },
                }),
            )
            .await?;
            print_json(&out)
        }
        Cmd::Picker { cmd } => match cmd {
            PickerCmd::Get => {
                let out = passerelle_core::control::call(&paths, "picker.get", json!({})).await?;
                print_json(&out)
            }
            PickerCmd::Preview => {
                let out =
                    passerelle_core::control::call(&paths, "picker.preview", json!({})).await?;
                print_json(&out)
            }
            PickerCmd::Apply => {
                let out = passerelle_core::control::call(&paths, "picker.apply", json!({})).await?;
                print_json(&out)
            }
        },
        Cmd::Auth { cmd } => match cmd {
            AuthCmd::Copilot { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.copilot.start",
                    json!({"host_id": host_id}),
                )
                .await?;
                let url = out
                    .get("verification_url")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let code = out
                    .get("user_code")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                println!("Open {url}");
                println!("Code: {code}");
                println!("Waiting for the sign-in…");
                let start = out.get("start").cloned().unwrap_or(Value::Null);
                let done = passerelle_core::control::call(
                    &paths,
                    "auth.copilot.finish",
                    json!({"host_id": host_id, "start": start}),
                )
                .await?;
                print_json(&done)
            }
            AuthCmd::Grok { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.grok.start",
                    json!({"host_id": host_id}),
                )
                .await?;
                println!(
                    "Open {}",
                    out.get("verification_url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                );
                println!(
                    "Code: {}",
                    out.get("user_code")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                );
                println!("Waiting for the sign-in…");
                let start = out.get("start").cloned().unwrap_or(Value::Null);
                let done = passerelle_core::control::call(
                    &paths,
                    "auth.grok.finish",
                    json!({"host_id": host_id, "start": start}),
                )
                .await?;
                print_json(&done)
            }
            AuthCmd::CodeBuddy { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.codebuddy.start",
                    json!({"host_id": host_id}),
                )
                .await?;
                println!(
                    "Open {}",
                    out.get("verification_url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                );
                println!("Waiting for the sign-in…");
                let start = out.get("start").cloned().unwrap_or(Value::Null);
                let done = passerelle_core::control::call(
                    &paths,
                    "auth.codebuddy.finish",
                    json!({"host_id": host_id, "start": start}),
                )
                .await?;
                print_json(&done)
            }
            AuthCmd::GrokImport { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.grok.import",
                    json!({"host_id": host_id}),
                )
                .await?;
                print_json(&out)
            }
            AuthCmd::Openai { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.openai",
                    json!({"host_id": host_id}),
                )
                .await?;
                print_json(&out)
            }
            AuthCmd::OpenaiImport { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.openai.import",
                    json!({"host_id": host_id}),
                )
                .await?;
                print_json(&out)
            }
            AuthCmd::Antigravity { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.antigravity.import",
                    json!({"host_id": host_id}),
                )
                .await?;
                print_json(&out)
            }
            AuthCmd::Gemini { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.gemini.import",
                    json!({"host_id": host_id}),
                )
                .await?;
                print_json(&out)
            }
            AuthCmd::MistralImport { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.mistral.import",
                    json!({"host_id": host_id}),
                )
                .await?;
                print_json(&out)
            }
            AuthCmd::OpencodeImport { host_id } => {
                let out = passerelle_core::control::call(
                    &paths,
                    "auth.opencode.import",
                    json!({"host_id": host_id}),
                )
                .await?;
                print_json(&out)
            }
        },
        Cmd::Tiers { cmd } => match cmd {
            TiersCmd::Get => {
                let out = passerelle_core::control::call(&paths, "tiers.get", json!({})).await?;
                print_json(&out)
            }
            TiersCmd::Set { tier, target } => {
                let rule = json!({
                    "enabled": true,
                    "mode": "model",
                    "target": target,
                    "classes": ["main", "subagent", "workflow", "compaction", "auxiliary"],
                    "apply_to_explicit": true,
                    "context_guard": true,
                    "max_input_tokens": null,
                    "fallback": []
                });
                let out = passerelle_core::control::call(
                    &paths,
                    "tiers.set",
                    json!({"tier": tier, "rule": rule}),
                )
                .await?;
                print_json(&out)
            }
            TiersCmd::Native { tier } => {
                let rule = json!({
                    "enabled": false,
                    "mode": "native",
                    "target": null,
                    "classes": ["main", "subagent", "workflow", "compaction", "auxiliary"],
                    "apply_to_explicit": true,
                    "context_guard": true,
                    "max_input_tokens": null,
                    "fallback": []
                });
                let out = passerelle_core::control::call(
                    &paths,
                    "tiers.set",
                    json!({"tier": tier, "rule": rule}),
                )
                .await?;
                print_json(&out)
            }
        },
    }
}

fn print_json(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

---
name: rust-cli-tui
description: Production Rust CLI and TUI application development with clap, ratatui, crossterm, and cargo-dist. Use when building Rust command-line tools, terminal user interfaces, argument parsers, shell completions, man pages, panic-safe terminal recovery, CLI integration/snapshot tests, or cross-platform binary releases.
license: MIT
metadata:
  author: kerryhatcher
  repository: https://github.com/kerryhatcher/rusty-dev
---

# Rust CLI and TUI Applications

Build fast, scriptable, cross-platform Rust command-line (CLI) and terminal user interface (TUI) programs. Pair with `rust-dev` for general Cargo, lint, MSRV, testing, and supply-chain standards.

## Recommended Crate Stack

Prefer pure-Rust crates that run identically on Linux, macOS, and Windows:

| Purpose | Crate | Guidance |
|---------|-------|----------|
| Argument parsing | `clap` | Enable `derive` and `env` features for typed flags, subcommands, and env var bindings. |
| Shell completions | `clap_complete` | Generate completion scripts for Bash, Zsh, Fish, and PowerShell. |
| Manual pages | `clap_mangen` | Generate `man` pages directly from the `clap` command definition. |
| TUI layout | `ratatui` | Immediate-mode terminal widgets and frame loop. |
| Terminal backend | `crossterm` | Cross-platform raw mode, alternate screen, and keyboard/resize events. |
| Diagnostics | `thiserror` / `miette` | Use `thiserror` for library errors and `miette` for rich user-facing diagnostics. |
| ANSI styling | `anstyle` | Lightweight terminal colors without a heavy dependency tree. |

## Project Layout & Configuration Priority

- Put core logic in `src/lib.rs` and keep only the entry point in `src/main.rs` so unit, doc, property, fuzz, and integration tests can exercise the logic directly.
- Define arguments with `clap::Parser`:

```rust
use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(version, about = "Inspect project manifests")]
pub struct Cli {
    /// Path to the configuration file.
    #[arg(short, long, env = "MY_TOOL_CONFIG")]
    pub config: Option<PathBuf>,

    /// Write output as JSON.
    #[arg(long)]
    pub json: bool,
}
```

- Enforce this configuration precedence order (and test every adjacent pair):
  1. Command-line flags
  2. Environment variables
  3. Configuration file
  4. Default values

## Output Streams, Colors, and Exit Codes

Follow the Command Line Interface Guidelines (`clig.dev`):

- Write primary data to `stdout`; write diagnostics, progress, and errors to `stderr`.
- Provide `--json` (or another structured output mode) when scripts consume the output.
- Respect `NO_COLOR`: disable ANSI colors whenever `NO_COLOR` is set and non-empty, or when `stdout` is not a terminal (`std::io::IsTerminal`).
- Return standard exit codes: `0` success, `1` runtime error, `2` CLI usage/argument error.
- Never panic on malformed files, invalid UTF-8, or broken pipes; return a clear error message and non-zero exit code.

## TUI Architecture and Terminal Recovery

Structure TUIs with **Model-View-Update**:
- **Model**: Holds application state, selection indices, and data buffers.
- **View**: Pure function drawing widgets onto a `ratatui::Frame` from the model.
- **Update**: Event loop reading `crossterm::event::Event` values and mutating the model.

Always restore the terminal on normal exit **and** on panic so raw mode never leaves the user's terminal broken. Use `ratatui::run` (initializes terminal, installs panic hook, restores on exit):

```rust
use ratatui::DefaultTerminal;
use std::io;

fn main() -> io::Result<()> {
    ratatui::run(app)
}

fn app(terminal: &mut DefaultTerminal) -> io::Result<()> {
    loop {
        terminal.draw(|frame| {
            // Render widgets from Model here.
        })?;
        // Poll crossterm::event::poll and update Model; break on quit.
        break;
    }
    Ok(())
}
```

- Move network I/O or large file reads to a background thread or `tokio` task and communicate with the render loop via a **bounded channel** so rendering stays responsive.

## Security Rules

- **Never pass secrets as CLI arguments** (visible to other local users in the process table). Read tokens/secrets from environment variables, permission-restricted files, or `stdin`.
- Validate file paths before writing files or extracting archives to prevent path traversal.
- Never pass untrusted input to a shell (`sh -c`). Use `std::process::Command` with explicit argument arrays.

## Testing

- **CLI integration tests**: Use `assert_cmd`, `snapbox`, or `env!("CARGO_BIN_EXE_<name>")` in `tests/` to verify flags, exit codes, `stdout`, and `stderr`. Configure child `Command` env via `.env_clear()` / `.env()` rather than mutating process-wide env vars.
- **Snapshots**: Use `insta` (`cargo insta review`) for `--help` output, JSON payloads, and rendered terminal frames.
- **Headless TUI unit tests**: Render into `ratatui::backend::TestBackend` and assert on the in-memory buffer without a real TTY:

```rust
#[cfg(test)]
mod tests {
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn renders_title_bar() {
        let backend = TestBackend::new(40, 10);
        let mut terminal = Terminal::new(backend).expect("create test terminal");
        terminal
            .draw(|frame| {
                frame.render_widget(ratatui::widgets::Paragraph::new("Status: OK"), frame.area());
            })
            .expect("draw frame");

        let buffer = terminal.backend().buffer();
        let line: String = (0..10).map(|x| buffer[(x, 0)].symbol()).collect();
        assert_eq!(line, "Status: OK");
    }
}
```

- **Hostile input tests**: Assert malformed/truncated/empty input returns a non-zero exit code with no `"panicked at"` in `stderr`.

## Packaging and Distribution

- Build precompiled archives for `x86_64` and `aarch64` on Linux, macOS, and Windows (e.g., via `dist` for GitHub Actions workflows, shell/PowerShell installers, and Homebrew formulas). Name them `{bin}-{target}.tar.gz` / `.zip` with full target triples so `cargo-binstall` finds them. Use musl for portable Linux binaries and `+crt-static` MSVC builds for Windows, including `aarch64-pc-windows-msvc`.
- Bundle generated shell completions (`clap_complete`) and `man` pages (`clap_mangen`) inside release archives.
- Configure `[package.metadata.binstall]` in `Cargo.toml` for `cargo-binstall` users.
- Publish SHA-256 checksums, SLSA build provenance attestations, and an SBOM with every release.
- Reach users through package managers that consume those archives: homebrew-core (build from source, autobump), winget (portable zip manifests), Scoop, and `.deb`/`.rpm` from `cargo-deb`/`cargo-generate-rpm`. Flatpak, Snap, and AppImage do not suit plain CLIs.

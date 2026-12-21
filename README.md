# internet-optimizer

A user-friendly terminal dashboard for diagnosing, monitoring, and tuning an
internet connection. Built in Rust for Linux and macOS.

## Features

- **Live dashboard** — latency history sparkline, jitter, connection health score,
  and rolling recommendations. Monitors continuously and can be paused with `m`.
- **Real diagnostics** — TCP handshake latency/p95/jitter/loss (no raw sockets or
  root required), HTTP download/upload throughput, DNS resolver comparison using
  hand-built UDP DNS queries, and IPv4 path MTU discovery.
- **Reversible system tweaks** — DNS resolver, congestion control, socket buffers,
  TCP Fast Open, and IPv6 on Linux; DNS and TCP buffers on macOS. Every command is
  displayed before execution and applied values are recorded so they can be
  restored later.
- **Headless mode** — run one-off checks from scripts or over SSH.

## Usage

```bash
cargo run                      # full-screen dashboard
cargo run -- --diagnose        # one-shot text report
cargo run -- --dns             # compare DNS resolvers
cargo run -- --speed           # download + upload test
cargo run -- --list-tweaks     # show available tweaks and why others are unavailable
cargo run -- --init-config     # write the default TOML config
cargo run -- --revert-all      # restore every applied tweak
cargo run -- --dry-run         # preview tweak commands without running them
```

Add `--config <path>` to use a different configuration file and `-v` to enable
verbose logs in `$XDG_STATE_HOME/internet-optimizer/internet-optimizer.log`.

### Dashboard keys

| Key | Action |
| --- | --- |
| `r` | Full diagnostic (latency, DNS, throughput, MTU) |
| `d` | DNS benchmark only |
| `s` | Speed test only |
| `m` | Start/pause live monitoring |
| `Tab` | Next screen |
| `1`–`4` | Dashboard / Diagnostics / Tweaks / Help |
| `↑`/`↓` | Select a tweak |
| `Enter` | Preview and apply the selected tweak |
| `u` | Revert the selected tweak |
| `q` / `Esc` | Quit |

## Configuration

`--init-config` writes `~/.config/internet-optimizer/config.toml` (or
`$XDG_CONFIG_HOME/internet-optimizer/config.toml`). Edit it to change latency
targets, DNS resolvers, throughput test size, monitoring interval, and the speed
test endpoint. The endpoint must implement Cloudflare's `/__down?bytes=N` and
`/__up` endpoints; the default is `https://speed.cloudflare.com`.

## Safety notes

- Diagnostic and monitoring functions never require elevation.
- Tweak application leaves the TUI first, prints the exact commands, and asks for
  confirmation. Commands are prefixed with `sudo` when needed.
- Previous sysctl/DNS values are stored in
  `$XDG_STATE_HOME/internet-optimizer/applied.json` so `u` (or `--revert-all`)
  can restore them.
- Tweaks are system-wide and can affect all applications. Review the risk label
  and the commands before confirming, especially `Disable IPv6`.
- MTU discovery uses the system `ping` binary. It reports `unknown` when ping is
  unavailable.

## Current limitations

- Automatic tweaks target Linux and macOS only; diagnostics work anywhere Rust
  and the HTTP endpoint are available.
- Throughput results depend on the remote speed endpoint and current load.
- Linux DNS changes require `systemd-resolved` (`resolvectl`); macOS changes use
  `networksetup` on the detected primary network service.

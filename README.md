<p align="center">
  <img src="https://raw.githubusercontent.com/imthor/quotabar/main/mobile/icon.png" alt="QuotaBar logo" width="420" />
</p>

# QuotaBar <a href="https://crates.io/crates/quotabar"><img src="https://img.shields.io/crates/v/quotabar" alt="Crates.io"></a> <a href="https://github.com/imthor/quotabar/actions/workflows/release.yml"><img src="https://github.com/imthor/quotabar/actions/workflows/release.yml/badge.svg" alt="Release"></a>

See how much quota you have left in Claude Code, Codex, Grok Build and Antigravity, and when it resets. QuotaBar runs on your own computer and shows the result in your terminal, browser, Android phone or iPad.

<p align="center">
  <img src="https://raw.githubusercontent.com/imthor/quotabar/main/screenshots/cli.png" alt="quotabar status in a terminal, showing the quota left and reset times for Claude, Codex and Grok Build" width="700" />
</p>

## Installation

### Prebuilt binary (recommended)

Install a prebuilt binary directly into `~/.cargo/bin` without compiling from source using [`cargo-binstall`](https://github.com/cargo-bins/cargo-binstall):

```sh
cargo binstall quotabar
```

You can also download prebuilt binaries directly from the [GitHub Releases](https://github.com/imthor/quotabar/releases) page.

### From crates.io

```sh
cargo install quotabar
```

Published on [crates.io](https://crates.io/crates/quotabar).

### Quick start

```sh
quotabar setup
quotabar status
```

`quotabar setup` finds the tools you have, creates a config file and starts a background service on macOS, Linux or Windows. Sign in to each tool on that computer first.

## Commands

| Command              | What it does                                                              |
| -------------------- | ------------------------------------------------------------------------- |
| `quotabar status`    | Show quotas. Add `--live` to check the tools now, or `--json` for scripts |
| `quotabar token`     | Print the token for the web dashboard                                     |
| `quotabar pair`      | Show a QR code to connect a phone                                         |
| `quotabar setup`     | Set up again. Your tokens are kept                                        |
| `quotabar uninstall` | Remove the service and hooks. Add `--purge` to delete your data too       |

## Web dashboard

Open `http://127.0.0.1:8787/` and enter the token from `quotabar token`.

<p align="center">
  <img src="https://raw.githubusercontent.com/imthor/quotabar/main/screenshots/web.png" alt="Quotas page of the web dashboard" width="700" />
</p>

## Phone and tablet

Other devices connect through [Tailscale](https://tailscale.com/docs/reference/tailscale-cli/serve), so nothing is public.

- **Android:** install the [Android app](https://imthor.github.io/apps/quotabar/) (or build from [mobile/README.md](mobile/README.md)), run `quotabar pair` on your computer, then scan the code from **Devices**. If another app already uses your computer's Tailscale address, QuotaBar adds a port to its own, such as `:8787`.
- **iPad:** open your computer's Tailscale HTTPS address in Safari, then choose **Share → Add to Home Screen**. For reset notifications, build the app in `ios` with Xcode and [XcodeGen](https://github.com/yonaskolb/XcodeGen), and add `"null"` to `origins` in the config. That lets other local pages ask for access too, so keep your tokens private.

The Android app shows your quotas and activity, and has a home screen widget:

<p align="center">
  <img src="https://raw.githubusercontent.com/imthor/quotabar/main/screenshots/app-quotas.png" alt="Quotas page of the Android app" width="250" />
  <img src="https://raw.githubusercontent.com/imthor/quotabar/main/screenshots/app-activity.png" alt="Activity page of the Android app" width="250" />
  <img src="https://raw.githubusercontent.com/imthor/quotabar/main/screenshots/widget.png" alt="QuotaBar widget on an Android home screen" width="250" />
</p>

## Several computers

Install QuotaBar on each one and add them all under **Devices**. In each config file:

- Give every computer a different `host` name.
- Use the same account name in `accounts` only for the same account.
- To add a computer to a web dashboard served by another one, put that dashboard's HTTPS address in the added computer's `origins`.

## Configuration

`config.json` and the database are in `~/.local/share/quotabar`, or `%LOCALAPPDATA%\quotabar` on Windows. Restart the service after a change. See the [example](config.example.json).

| Key        | Meaning                                                        |
| ---------- | -------------------------------------------------------------- |
| `host`     | Name shown for this computer                                   |
| `port`     | Local port                                                     |
| `clients`  | Access tokens, one per device. Remove one to block that device |
| `accounts` | Tools to check, each with a name for the account               |
| `origins`  | Other web addresses allowed to read from this computer         |

## Where the data comes from

QuotaBar never reads your passwords, login tokens, prompts or transcripts.

| Tool        | Source                                                                    |
| ----------- | ------------------------------------------------------------------------- |
| Claude Code | Its status line, through `quotabar hook claude`. Updates while you use it |
| Codex       | `codex app-server`                                                        |
| Grok Build  | `grok agent stdio`                                                        |
| Antigravity | `agy usage --json`, version 1.5.22 or later                               |

Tools other than Claude Code are checked every 5 minutes. Quota history is kept for 30 days and runs for a year.

Runs are counted by hooks in Claude Code, Codex, Grok Build and Antigravity, which `quotabar setup` can add. An Antigravity run is one completed prompt, including its subagents and background tasks. For Grok Build, `quotabar setup` can install a `Stop` hook in `~/.grok/hooks/quotabar.json` (which counts completed `end_turn` prompts) and an optional `[ui.status_line]` command (`quotabar hook grok-status`) in `~/.grok/config.toml` to record the model for interactive TUI turns. Note that `[ui.status_line]` replaces Grok's built-in status row (QuotaBar prints the active model and latest quota summary instead), and `quotabar setup` leaves any existing custom `[ui.status_line]` untouched; headless `grok -p` turns, non-UUID/remote-turn IDs, and turns shorter than Grok's 300 ms status debounce may record without a model (or, for non-UUID IDs, not be counted). To record a run from your own script, use `quotabar record Codex "$(openssl rand -hex 16)"`.

## Security

- The server listens only on `127.0.0.1`, is read-only and needs a token for all data.
- Share it with Tailscale Serve. Don't use Tailscale Funnel or port forwarding.
- Don't commit `config.json` or the database.

## API

Send `GET /api/v1/<name>` with the header `Authorization: Bearer <token>`.

| Name                  | Returns                                                                                                           |
| --------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `health`              | Server status                                                                                                     |
| `snapshot`            | Latest quotas                                                                                                     |
| `series`              | One quota over time, as `[time, left, reset]`. Takes `provider`, `account`, `pool`, `bucket` and `days` (1 to 30) |
| `runs`                | Runs per model, as pairs of 15-minute slot (Unix time / 900) and count                                            |
| `history`, `activity` | Full records, for older apps                                                                                      |

## Development

You need Rust, Node 22+, JDK 17+, Python 3 and Playwright.

```sh
python3 -m pip install playwright
python3 -m playwright install chromium
./test.sh
```

The tests use stand-ins, not your accounts. To build the Android app, see [mobile/README.md](mobile/README.md).

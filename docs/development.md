# Claude Halo for developers

How Claude Halo works, how to build it, and how to contribute. For what it does and how to install it, see the [README](../README.md).

## How it works

```
Claude Code ── hooks ──────► claude-halo hook ──► named pipe ──┐
            └─ status line ► claude-halo tap ─────────────────┤
                                                              ▼
                       session registry + transcripts ──► collector (Rust) ──► island and bar (WebView)
```

- **Hooks** (the official contract) carry sessions, tools, permissions, questions, subagents and failures.
- The **status line** is wrapped by `claude-halo tap`, which passes its input unchanged to your existing status line command and reads the usage limits from it.
- The **session registry** and **transcripts** are only read, to find running processes, titles, branches and API errors, and to check what hooks may have missed: a subagent is ended when its files say it finished or when the task list sent at the end of a turn no longer has it, and shows as without news after 15 minutes of silence.
- The **launch bar** runs your installed `claude` command (`claude -p` in stream-json). Permissions of tasks started from the bar go through a local MCP bridge (`--permission-prompt-tool mcp__halo__approve`). Halo never reads your credentials and never calls an API itself.

### Behaviour

- **Nothing on screen without a session.** The island fades in with the first Claude session and fades out a few seconds after the last one ends.
- **Never steals focus.** The window cannot be activated; clicks outside the shape go through to the window below.
- **Games and full screen.** When a full-screen app covers the main display, everything is hidden except a small pill if a blocking question is waiting. Answer keys work without leaving the game.
- **Almost free at rest.** No polling: hooks, process handles and window events wake it up. Animations run only while something moves, with a fixed-step spring that looks the same at 60 Hz and 240 Hz. See [motion](motion.md).
- **Several accounts.** Each Claude configuration directory (`CLAUDE_CONFIG_DIR`) is an account; sessions keep their account.
- **Robust.** Hooks never block Claude: if Claude Halo is closed, events are spooled and replayed at start. Ended processes, truncated transcripts, display and DPI changes and sleep are handled.
- **Usage limits.** The 5-hour and weekly usage come from Claude Code's status line (Pro, Max and Ultra plans). An alert shows once at 80, 90 and 95 %, then the percentage stays in the island. Nothing is estimated: a value that is not known is not shown.

### Voice

Dictation and reading run on the computer; nothing is sent online except the optional correction, which goes through your own `claude` command. The voice is installed once from the settings (about 600 MB, downloaded from the official sherpa-onnx releases and checked against pinned SHA-256 digests). It runs in a separate process (`claude-halo-voice`) that stops after 5 minutes without use and dies with Halo. Dictation only starts from the shortcut actually held down (never from Alt Gr typing on layouts that have it) and always ends: on release, the same shortcut, Esc, a click on the island or the bar, 10 seconds away from the window it started in, 30 seconds of silence or 5 minutes at most.

- Recognition uses Parakeet TDT 0.6B v3 by default; Whisper large-v3 turbo is an option. Claude (Haiku) then fixes misheard technical terms using the session's own vocabulary (repository and file names, terms from its CLAUDE.md) plus an optional personal dictionary, and shows the change as a word diff.
- Reading uses Piper in French and Kokoro in English; code blocks are announced, not read, and answers longer than two minutes offer a spoken summary.
- The choice of engines comes from [a reproducible benchmark](voice-benchmark.md) on public multi-speaker data and synthetic technical phrases.

### Remote Control

Each session shows whether [Remote Control](https://code.claude.com/docs/en/remote-control) is on, read from the documented `CLAUDE_CODE_BRIDGE_SESSION_ID` variable. Sessions opened from the launch bar can start with `--remote-control`.

For a session already open in a terminal, Claude Code only offers `/remote-control` from inside. By default, the phone button copies that command and brings the terminal back. With the **Remote Control** setting on (off by default), Halo types it for you, only when all of these hold:

- the session has been idle for 5 seconds, with no question, permission or tool running;
- the console input buffer is empty;
- the prompt is read as empty, without ambiguity, from the terminal screen;
- the target process is the `claude` process registered for that session.

The change is proven by the session registry within 8 seconds, then confirmed by the documented variable. Otherwise, or at the slightest doubt, Halo copies the command instead. WSL sessions always fall back to copying.

Two of these signals are not documented by Claude Code: the prompt line read from the screen and the `bridgeSessionId` field of the registry. They live in a single module (`crates/halo-core/src/undocumented.rs`). Halo checks them at start; if a Claude Code update changes them, automatic sending turns itself off and the settings say why. Risk: Halo reads the terminal screen and writes into another process's console (`WriteConsoleInput`), which corporate antivirus or EDR tools may flag.

## Build

Requirements: [Rust](https://rustup.rs) and Node.js 22.

- **Windows** 10 or 11: the MSVC toolchain and the WebView2 runtime (included in Windows 11).
- **macOS** 11 or later: the Xcode command line tools.
- **Linux**: the WebKitGTK 4.1, GTK 3 and ALSA development packages (`libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libasound2-dev` on Ubuntu).

```sh
cargo build --release -p claude-halo
cargo test --workspace
node --test tests-ui/
```

No test or tool may open a window. Every process is started with `platform::command`, which never shows a console on Windows (`CREATE_NO_WINDOW`); Clippy refuses `Command::new` anywhere else. Only the terminal asked for by the user opens through `platform::window_command`. The Node tools start processes with `windowsHide: true`.

Installers are built by Tauri: `npx @tauri-apps/cli build --config app/tauri.release.conf.json` (NSIS and MSI on Windows; `--bundles app,dmg --target universal-apple-darwin` on macOS; `--bundles appimage,deb,rpm` on Linux). Release builds need the updater signing key; the release workflow has it.

## Command line

The installed app is also a command line tool.

| Command | |
|---|---|
| `claude-halo setup [--dry-run] [--no-startup]` | Connects Halo to Claude (hooks and status line in each `settings.json`, after a backup), and starts it with the system. The dry run prints every change, with the diff of each file. |
| `claude-halo teardown [--dry-run] [--keep-data]` | Removes exactly what was added: hooks, status line wrapper, start with the system, plugins and data. `--keep-data` keeps the installed plugins with their data. |
| `claude-halo install [--exe <path>]` / `uninstall` | Only connects or disconnects Claude. The hooks call the program that runs the command unless `--exe` names another one, which must exist. |
| `claude-halo restore` | Run by the installer: once Halo has been set up, connects Claude again with the installed program and restores the start with the system. An install over an existing version keeps the connection; only an uninstall asked by the user removes it. |
| `claude-halo bar` | Opens or closes the launch bar (to bind to a desktop shortcut on Wayland). |
| `claude-halo welcome` | Opens the first-launch assistant again. |
| `claude-halo demo` | Runs the island with test data, driven by state names on stdin. |
| `claude-halo collect` | Headless collector, prints the model as JSON lines. |
| `claude-halo replay <transcript.jsonl>` | Replays a transcript through the model. |
| `claude-halo plugin install\|update\|enable\|disable\|remove\|list` | Manages plugins. |

Claude Code installed in **WSL** is found too: Halo adds the same hooks to `~/.claude/settings.json` of each chosen distribution, calling the Windows executable through WSL interop.

## Project layout

- `crates/halo-core`: hook contract, session model, transcript reader, settings installer, updates, IPC. No UI, fully tested.
- `crates/halo-voice`: the voice process (sherpa-onnx).
- `app`: the Tauri application and the command line.
- `ui`: the island, the launch bar and the first-launch assistant (plain HTML, CSS and JavaScript). Open `ui/index.html?state=expanded` or `ui/launcher.html?state=answered` in a browser to see a state with test data.
- `tools`: interface checks with headless Chrome (`check-layout.mjs`, `click-test.mjs`, `check-clip.mjs`, `check-edge.mjs`, `check-focus.mjs`), captures and videos (`capture.mjs`), the README visuals (`readme.mjs`), the Windows installer test (`installer-test.mjs`) and the release tool (`release.mjs`).
- `site`: the download page, built with the update feeds by `tools/release.mjs site`.

### README visuals

The images and the animation of the README are generated from the demo states, with neutral demo data:

```sh
FFMPEG=/path/to/ffmpeg node tools/readme.mjs .
```

It needs Google Chrome and an ffmpeg build with `libwebp`, and writes `docs/images/readme/<language>/`.

## Languages

Claude Halo follows the language of the system and can be switched in the settings; the change applies immediately.

Every text lives in `ui/locales/<language>.json`, one file per language, English (`en.json`) being the reference. Keys are hierarchical and the same files serve the island, the bar and the command line:

```json
{
	"island": {
		"sessions": { "one": "{count} session", "other": "{count} sessions" },
		"until": "until {time}"
	}
}
```

- `{name}` inserts a parameter, numbers are formatted for the language.
- An object with `one`, `other` (and `zero`, `two`, `few`, `many` when the language needs them) is a plural, chosen with `Intl.PluralRules`.
- Dates, relative times and durations use `Intl` in the selected language.
- A missing key falls back to English.

**To add a language**, copy `ui/locales/en.json` to `ui/locales/<code>.json` (for example `de.json`), translate the values and set `locale.name`. No code change is needed. Then run `node --test tests-ui/i18n.test.js`: it fails if a key is missing or extra, if a translation uses different parameters or plural shape than English, if a key is unused, or if text is hardcoded.

## Plugins

Plugins add their own items to the island (a build, a review, a deployment, a metric) and their own buttons, in Halo's templates so they look native. On Windows, each plugin runs in its own process inside an AppContainer with no capabilities: it reaches the network, files and commands only through Halo, which allows exactly what its manifest declares and the user accepted. A plugin that crashes or uses too much is stopped without taking Halo down. Plugins are turned off on macOS and Linux until they have a sandbox there.

Write your own with the [plugin API](plugins/index.md) and the [example](../examples/hello-plugin).

## Releases

`Prepare release` (manual workflow) bumps the version and drafts the changelog in a pull request; the notes are rewritten for users before merging. Merging tags the version and builds a draft release for Windows, macOS and Linux. Publishing the draft updates the download page, the update feeds and winget.

## Contributing

Issues and pull requests are welcome. Before opening a pull request, run the tests and the interface checks above; the CI runs them on Windows, macOS and Linux.

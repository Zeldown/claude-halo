# Claude Halo

A Dynamic Island for [Claude Code](https://code.claude.com) on Windows. A small black shape at the top of your screen shows what every Claude session is doing, morphs when one of them needs you, and lets you answer permissions and questions without switching windows.

![Transitions](docs/images/transitions.gif)

> Available in English and French. Claude Halo is an independent project, not affiliated with Anthropic.

## What it shows

| | |
|---|---|
| ![Compact](docs/images/compact.png) | **Working**: the current tool, running subagents and elapsed time. |
| ![Multi](docs/images/multi.png) | **Several sessions**: the most urgent one in the middle, the next one in a bubble. |
| ![Permission](docs/images/permission.png) | **Permission requested**: opens by itself, without stealing focus. The answer buttons (allow, deny, always allow) are being wired; until then the island sends you to the terminal. |
| ![Question](docs/images/ask.png) | **Blocking question** (`AskUserQuestion`): pick an option and answer. |
| ![Problem](docs/images/problem.png) | **Problem**: rate limit, outage, crashed session, repeated tool failures. An outage shared by several sessions gives a single alert. |
| ![Done](docs/images/done.png) | **Done**: a short confirmation, then back to rest. |

Hovering the island expands it: account, 5-hour and 7-day usage, every session with its project, branch and origin (terminal or Claude Desktop), and the tree of subagents.

![Expanded](docs/images/expanded.png)

## Behaviour

- **Nothing on screen without a session.** The island fades in with the first Claude session and fades out a few seconds after the last one ends. With sessions open and nothing to report, it is a thin pill.
- **Never steals focus.** The window cannot be activated; clicks outside the shape go through to the window below.
- **Games and full screen.** When a full-screen app covers the main display, everything is hidden except a small amber pill if a blocking question is waiting.
- **Almost free at rest.** No polling: hooks, process handles and window events wake it up. Animations run only while something moves, with a fixed-step spring that looks the same at 60 Hz and 240 Hz.
- **Several accounts.** Each Claude configuration directory (`CLAUDE_CONFIG_DIR`) is an account; sessions keep their account.
- **Robust.** Hooks never block Claude: if Claude Halo is closed, events are spooled and replayed at start. Crashed sessions, truncated transcripts, display and DPI changes and sleep are handled.
- **Usage limits.** The 5-hour and weekly usage come from Claude Code's status line (Pro, Max and Ultra plans), shown as thin gauges with their reset time. An alert appears at 80% and at 95%, and when a limit is reached, with the time work resumes. Nothing is estimated: a value that is not known is not shown, and an old value says when it was measured. In full screen, only a reached limit is shown.
- `Ctrl` `Alt` `Space` pins the expanded view.

### Voice

Dictation and reading run on your PC; nothing is sent online except the optional correction, which goes through your own `claude` command. Install the voice once from Settings (about 600 MB, downloaded from the official sherpa-onnx releases and checked against pinned SHA-256 digests).

- `Ctrl` `Alt` `D` dictates: hold to talk, or tap to start and tap again to stop. With the launcher bar open, text goes into its field and you can keep typing; otherwise it goes into the Claude Code session of the terminal in front, at the prompt, without sending. End with "send" (or "envoie") to send, after a preview of the correction.
- Recognition uses Parakeet TDT 0.6B v3 by default; Whisper large-v3 turbo is an option. Claude (Haiku) then fixes misheard technical terms using the session's own vocabulary (repository and file names, terms from its CLAUDE.md) plus your personal dictionary, and shows the change as a word diff.
- `Ctrl` `Alt` `L` reads the last answer aloud (Piper in French, Kokoro in English); code blocks are announced, not read, and answers longer than two minutes offer a spoken summary.
- The choice of engines and defaults comes from [a reproducible benchmark](docs/voice-benchmark.md) on public multi-speaker data and synthetic technical phrases.

### Remote Control

Each session shows whether [Remote Control](https://code.claude.com/docs/en/remote-control) is on, read from the documented `CLAUDE_CODE_BRIDGE_SESSION_ID` variable. Sessions opened from the launcher bar can start with `--remote-control`.

For a session already open in a terminal, Claude Code only offers `/remote-control` from inside. By default, the phone button copies that command and brings the terminal back. With the **Remote Control** setting on, Halo types it for you, only when all of these hold:

- the session has been idle for 5 seconds, with no question, permission or tool running;
- the console input buffer is empty;
- the prompt is read as empty, without ambiguity, from the terminal screen;
- the target process is the `claude.exe` registered for that session.

The change is proven by the session registry within 8 seconds, then confirmed by the documented variable. Otherwise, or at the slightest doubt, Halo copies the command instead. WSL sessions always fall back to copying.

Two of these signals are not documented by Claude Code: the prompt line read from the screen and the `bridgeSessionId` field of the registry. They live in a single module (`crates/halo-core/src/undocumented.rs`). Halo checks them at start; if a Claude Code update changes them, automatic sending turns itself off and the settings say why. Risk: Halo reads the terminal screen and writes into another process's console (`WriteConsoleInput`), which corporate antivirus or EDR tools may flag.

## How it works

```
Claude Code ── hooks ──────► claude-halo hook ──► named pipe ──┐
            └─ status line ► claude-halo tap ─────────────────┤
                                                              ▼
                       session registry + transcripts ──► collector (Rust) ──► island (WebView2)
```

- **Hooks** (the official contract) carry sessions, tools, permissions, questions, subagents and failures.
- The **status line** is wrapped by `claude-halo tap`, which passes its input unchanged to your existing status line command and reads the usage limits from it.
- The **session registry** and **transcripts** are only read, to find running processes, titles, branches and API errors.

## Build

Requirements: Windows 10 or 11, [Rust](https://rustup.rs) (MSVC toolchain), and the WebView2 runtime (included in Windows 11).

```sh
cargo build --release -p claude-halo
cargo test --workspace
node --test tests-ui/mode.test.js tests-ui/i18n.test.js
```

The binary is `target/release/claude-halo.exe`.

On macOS (11 or later), the Xcode command line tools and Rust are enough: the same commands give `target/release/claude-halo`, and `npx @tauri-apps/cli build --bundles app,dmg --target universal-apple-darwin` builds the app and its disk image for Apple silicon and Intel.

On Linux, install the WebKitGTK 4.1, GTK 3 and ALSA development packages (`libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libasound2-dev` on Ubuntu), then `npx @tauri-apps/cli build --bundles appimage,deb,rpm` builds the AppImage and both packages.

## Install

On macOS, open the `.dmg` from the [download page](https://zeldown.github.io/claude-halo/) and drag Claude Halo into Applications. It is not notarized by Apple yet: the [first launch page](https://zeldown.github.io/claude-halo/mac/) shows how to allow it once. The bar opens with ⌃⌥Space and ⌃⌥⇧Space pins the island, since macOS refuses shortcuts made of Option alone. "Uninstall" in the island settings removes the hooks, the login item and the data, then moves the app to the Trash.

On Linux, take the AppImage, the `.deb` or the `.rpm` from the [download page](https://zeldown.github.io/claude-halo/); the [Linux page](https://zeldown.github.io/claude-halo/linux/) has the commands. The bar opens with Ctrl+Alt+Space, since Alt+Space is the window menu of Linux desktops. On Wayland, Halo runs through XWayland to stay on top without taking focus, and global shortcuts belong to the desktop: bind one to `claude-halo bar`. The AppImage updates itself; with a package, Halo offers the new version and asks for your password to install it.

On Windows, build it, then let it install itself. Always look at the dry run first: it prints every change, including the diff of each `settings.json`.

```sh
claude-halo setup --dry-run
claude-halo setup
```

`setup` copies the program to `%LOCALAPPDATA%\Programs\Claude Halo`, starts it with Windows (`--no-startup` to skip) and connects it to Claude: it adds its hooks and wraps the status line in the `settings.json` of each Claude configuration directory. Every `settings.json` is backed up first, your other hooks are left untouched, and running it again changes nothing.

Claude Code installed in **WSL** is found too: `setup` adds the same hooks to `~/.claude/settings.json` of each distribution where it is installed, calling the Windows `claude-halo.exe` through WSL interop, so WSL sessions show up with the others, marked with their distribution. "Open terminal" brings Windows Terminal to the front, without choosing the tab.

`claude-halo teardown` (with `--dry-run` first, and `--keep-data` to keep settings and plugins) removes exactly what was added: hooks, status line wrapper, start with Windows, plugins and data. `claude-halo install` and `uninstall` only connect or disconnect Claude.

Other commands:

| Command | |
|---|---|
| `claude-halo demo` | Runs the island with test data, driven by state names on stdin. |
| `claude-halo collect` | Headless collector, prints the model as JSON lines. |
| `claude-halo replay <transcript.jsonl>` | Replays a transcript through the model. |

## Development

- `crates/halo-core`: hook contract, session model, transcript reader, settings installer, IPC. No UI, fully tested.
- `app`: the Tauri application and the command line.
- `ui`: the island (plain HTML, CSS and JavaScript). Open `ui/index.html?state=expanded` in a browser to see a state with test data.
- `tools/capture.mjs` renders every state and the transition video with headless Chrome; `tools/check-clip.mjs` checks frame by frame that no content leaves the animated shape.

## Languages

Claude Halo follows the language of the system and can be switched from the language chip at the bottom of the expanded view; the change applies immediately.

Every text lives in `ui/locales/<language>.json`, one file per language, English (`en.json`) being the reference. Keys are hierarchical and the same files serve the island and the command line:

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

**To add a language**, copy `ui/locales/en.json` to `ui/locales/<code>.json` (for example `de.json`), translate the values and set `locale.name`. No code change is needed. Then run `node --test tests-ui/i18n.test.js`: it fails if a key is missing or extra, if a translation uses different parameters or plural shape than English, if a key is unused, or if text is hardcoded in the island or the command line.

Plugins will ship their own locale files, translated in their own namespace (`<plugin-id>:key`), with the same English fallback.

## Plugins

Plugins add their own items to the island (a build, a review, a deployment, a metric) and their own buttons, in Halo's templates so they look native. Each plugin runs in its own process inside a Windows AppContainer with no capabilities: it reaches the network, files and commands only through Halo, which allows exactly what its manifest declares and the user accepted. A plugin that crashes or uses too much is stopped without taking Halo down.

```sh
claude-halo plugin install <folder | file.zip | https://…/plugin.zip>
claude-halo plugin list
claude-halo plugin disable <id>
claude-halo plugin remove <id>
```

Write your own with the [plugin API](docs/plugins.md) and the [example](examples/hello-plugin).

## License

[MIT](LICENSE). The Inter font is distributed under the SIL Open Font License (`ui/fonts/LICENSE.txt`).

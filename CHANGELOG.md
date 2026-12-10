# Changelog

What changes in each version of Claude Halo, for the people who use it. Versions follow [semantic versioning](https://semver.org); betas end with `-beta.N`.

## 0.2.7 - 2026-12-10

### Fixed

- When you hover over the island, an alert with buttons (such as Dismiss) stays in place instead of giving way to the list of sessions, so its buttons can still be clicked.

## 0.2.6 - 2026-12-10

### Fixed

- Removing Halo while keeping your data (`claude-halo teardown --keep-data`) now also keeps your plugins and their data.
- Halo never opens a console window for the commands it runs in the background: only the terminal you ask for opens.

## 0.2.5 - 2026-12-09

### Fixed

- A finished subagent could stay shown as running in the island for hours, for example when Halo restarted or briefly lost contact with Claude Code. Halo now checks what each subagent is really doing: finished ones leave the island and resumed ones come back.
- A subagent silent for 15 minutes shows "No news" instead of running, until its end is confirmed.
- In a question with a single choice, one click on an option answers it, the recommended option already selected included.

## 0.2.4 - 2026-12-09

### Fixed

- Installing Halo over an existing version no longer disconnects it from Claude Code, and the installer reconnects a Halo that an earlier install had disconnected. Only uninstalling Halo removes the connection.
- Connecting Claude Code from the command line always points it at the Halo program you actually use.
- Opening the settings from the island folds it, so it no longer covers the top of the settings window.
- The focus outline only shows when you move around with the keyboard, not as soon as a window opens.

## 0.2.3 - 2026-12-09

### Improved

- Tap the dictation shortcut to dictate hands-free: press it again, hit Esc or click the island or the bar to stop. Dictation also stops on its own after 30 seconds of silence, 10 seconds away from the window you were dictating in, or 5 minutes.

### Fixed

- Dictation could keep listening without end after an update and could not be stopped. It now only starts when you actually hold the shortcut, never while typing characters with Alt Gr.
- Opening Halo while it is already running shows the launch bar instead of starting a second copy, and after an update the new version waits for the old one to close.
- The voice engine always closes with Halo.

## 0.2.2 - 2026-12-08

### Improved

- Plugins stay responsive while they wait for a slow command-line tool, and can run the many tools installed as .cmd or .bat scripts on Windows.
- After you click a plugin command, action or result, the plugin can open a web page in your browser. It can never open one on its own.

### Fixed

- In the launch bar, the details on the right of a row no longer disappear next to a long title.
- Plugin titles and rows cut short in the island and the bar show their full text when you hover them.

## 0.2.1 - 2026-12-08

### Added

- A real settings window, opened from the launch bar, the island or the new icon in the notification area. Find any setting with the search, reset one or all, and move around with the keyboard.
- Appearance with a live preview of the island and the bar: light or dark theme, six accent colors or your own, translucent bar, compact mode.
- Every shortcut can be changed, with a warning when a combination is already taken.
- An icon in the notification area to open the bar, pause notifications, reach plugins, settings and updates, or quit.
- You can choose which claude command Halo uses.
- Plugins can add commands and results to the launch bar. Their views show tables, lists, forms and logs right in the bar. A command or action that changes something always asks for your confirmation first.
- Paste a screenshot with Ctrl+V, or copy or drop image files on the launch bar, to show Claude what you mean. PNG, JPEG, GIF and WebP up to 5 MB each; the images stay in the conversation when you open it as a session or take a task over in the terminal.
- Plugins can give Claude new tools for the questions and tasks Halo starts; a tool that changes something always waits for your approval in Halo. Plugins are signed, install from registries, and update on their own unless they ask for more permissions.

### Improved

- Answering permissions and questions from the island is now on by default for new installations.

### Fixed

- On Linux, the .deb and .rpm packages now install what the notification area icon needs.

## 0.2.0 - 2026-12-08

### Added

- Halo now runs on macOS: a disk image for Apple silicon and Intel Macs, with the island under the menu bar and the launch bar on Control+Option+Space. A help page explains how to open an app that is not notarized yet.
- Halo now runs on Linux: AppImage, .deb and .rpm packages, with the launch bar on Ctrl+Alt+Space. On Wayland, the help page shows how to bind the launch bar to a shortcut of your desktop.
- Automatic updates on macOS and with the AppImage; with the .deb and .rpm packages, Halo tells you when a new version is ready and installs it when you click.

### Fixed

- The questions you ask from the launch bar no longer appear as sessions in the island or in your recent sessions.
- A session whose terminal was closed now leaves the island right away.
- The usage alert shows once per threshold (80, 90 and 95 %), closes on its own, then stays as a small percentage in the island.
- In the launch bar, the highlighted row follows the pointer and every clickable element shows a hand cursor.

## 0.1.0 - 2026-12-08

### Added

- An island at the top of the screen follows every Claude Code session: current tool, subagents, elapsed time and usage limits, and it stays out of the way when nothing happens.
- Answer permissions and questions from the island, without switching windows, including in full-screen games with dedicated keys.
- A launch bar on Alt+Space to ask Claude from anywhere, run a task, or continue in a terminal session of your choice.
- Voice dictation (Ctrl+Alt+D) and reading answers aloud (Ctrl+Alt+L), running on your PC.
- Remote Control status for each session, with an optional automatic start when it is safe.
- A guided setup on first launch, and automatic updates installed when Halo restarts, with a return to the previous version if a new one fails to start.
- English and French.

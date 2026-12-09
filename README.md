<div align="center">

# Claude Halo

**The Dynamic Island and launch bar for Claude Code.**

See what every Claude session is doing, answer it without leaving what you are doing, and ask Claude from anywhere.

<a href="https://zeldown.github.io/claude-halo/"><img src="docs/images/readme/en/download-windows.png" height="44" alt="Download for Windows"></a>&nbsp;
<a href="https://zeldown.github.io/claude-halo/"><img src="docs/images/readme/en/download-macos.png" height="44" alt="Download for macOS"></a>&nbsp;
<a href="https://zeldown.github.io/claude-halo/"><img src="docs/images/readme/en/download-linux.png" height="44" alt="Download for Linux"></a>

<sub>Free and open source · Windows, macOS and Linux · English and French · Unofficial project, not affiliated with Anthropic</sub>

<img src="docs/images/readme/en/hero.webp" alt="The island at the top of the screen follows a session, asks for a permission and a choice, then shows every session">

English · [Français](README.fr.md)

</div>

## Every session at a glance

A small island at the top of your screen shows what each Claude Code session is doing: the current step, the subagents at work, how long it has been running. Hover it to see all your sessions, their project and branch, and how much of your 5-hour and weekly limits is left. When nothing happens, it shrinks to a thin pill, and it disappears when no session is open.

![All sessions, their subagents and the usage limits in the expanded island](docs/images/readme/en/sessions.png)

## Answer without switching windows

When Claude needs a permission or asks you a question, the island opens by itself, without taking the focus from what you are typing. Allow, deny, or allow for good in this project; pick an answer and send it. In a full-screen game, a discreet pill and two answer keys let you reply without leaving the game.

![A permission request answered from the island, above the terminal](docs/images/readme/en/permission.png)

## Ask Claude from anywhere

Press **Alt+Space** (⌃⌥Space on a Mac, Ctrl+Alt+Space on Linux) and ask. Claude answers right in the bar, can search the web, and you choose the model and the effort. Paste a screenshot with **Ctrl+V** or drop images on the bar to show Claude what you mean. One more key turns the conversation into a full Claude Code session, in the terminal and project you want.

![An answer in the launch bar](docs/images/readme/en/bar.png)

## Hand over a task

Start a task from the bar and keep working: Claude runs it in the background, and each permission it needs shows up in the bar and in the island. Take it over in a terminal whenever you like.

![A task waiting for a permission in the launch bar](docs/images/readme/en/task.png)

## Talk instead of typing

Hold **Ctrl+Alt+D** and speak, or tap it to dictate hands-free until you press it again, hit Esc or click the island: your words land in the bar or at the prompt of the terminal in front, without being sent. Claude fixes the technical terms it misheard using your project's vocabulary, and shows you what it changed. **Ctrl+Alt+L** reads the last answer aloud. Recognition and voices run on your computer.

![Dictated text, corrected and waiting for confirmation in the island](docs/images/readme/en/voice.png)

## Continue on your phone

The island shows which sessions have Remote Control on, so you can follow them from the Claude app. Open a session from the bar with Remote Control already on, or let Halo turn it on for a session that is waiting (optional, off by default).

![Remote Control status for each session](docs/images/readme/en/remote.png)

## Your tools in the island and the bar

Plugins bring your builds, reviews and deployments into the island, and their commands and results into the launch bar, with their own buttons, in Halo's look. They run isolated and only get what you allow. A plugin directory and a developer kit are coming.

![A plugin alert in the island](docs/images/readme/en/plugins.png)

## Install in one click

Take the installer for your system on the [download page](https://zeldown.github.io/claude-halo/). On first launch, a short assistant checks that Claude Code is installed and signed in, explains each option in one sentence, and shows exactly what will change before connecting Halo to Claude. Then two guided tours show the island and the bar.

- **Updates** install themselves when Halo restarts, verified with Halo's own signature. If a new version fails to start, Halo goes back to the previous one.
- **Uninstalling** removes everything Halo added, and nothing else.
- **Your data stays yours.** Halo has no server and no account. It talks to Claude only through the `claude` command you already use, and never reads your credentials.

Requires [Claude Code](https://code.claude.com), installed and signed in. The builds are not code-signed yet: Windows may warn before the first launch, and a Mac asks for [one approval](https://zeldown.github.io/claude-halo/mac/). Linux users will find [the commands for each package](https://zeldown.github.io/claude-halo/linux/).

## For developers

How it works, building from source, the command line, languages and plugins: see [the developer documentation](docs/development.md). Changes are listed in the [changelog](CHANGELOG.md).

## License

[MIT](LICENSE). The Inter font is distributed under the SIL Open Font License (`ui/fonts/LICENSE.txt`).

Claude Halo is an unofficial project, not affiliated with or endorsed by Anthropic. Claude and Claude Code are trademarks of Anthropic.

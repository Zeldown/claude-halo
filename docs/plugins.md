# Claude Halo plugins (API v2)

A plugin adds its own items to the island (a running task, a review waiting for you, a build that failed, a progress bar, a metric next to the usage bars) and, since API v2, its own commands and search results to the bar. Halo draws everything with its own templates and animations, so every plugin looks native. A plugin never sends HTML.

This document is the contract. Within an API version, Halo only adds optional fields and methods, and both sides ignore what they do not know. Halo still loads API v1 plugins unchanged: a plugin that declares `"api": 1` never receives the v2 methods.

Plugins run on Windows only for now: on macOS and Linux they stay disabled until Halo has a sandbox there.

## Layout

A plugin is a folder:

```
my-plugin/
├─ halo-plugin.json      manifest
├─ my-plugin.exe         entry point (any language)
└─ locales/
   ├─ en.json            optional translations
   └─ fr.json
```

## Manifest

```json
{
	"api": 1,
	"id": "dev.example.builds",
	"name": "Builds",
	"version": "1.0.0",
	"description": "Shows the state of your builds.",
	"entry": { "command": "builds.exe", "args": [] },
	"permissions": {
		"network": ["api.example.com", "*.example.org"],
		"read": ["~/.config/builds/**/*.json"],
		"exec": ["git"],
		"sessions": "read",
		"memoryMb": 64
	},
	"maxUrgency": "problem",
	"priority": 50,
	"locales": { "en": "locales/en.json", "fr": "locales/fr.json" }
}
```

| Field | | Rules |
|---|---|---|
| `api` | required | `1` or `2` |
| `id` | required | reverse domain, lowercase letters, digits and `-` (`dev.example.builds`) |
| `name`, `version` | required | `version` is `major.minor.patch` |
| `entry.command` | required | a path inside the plugin folder |
| `permissions.network` | | HTTPS hosts the plugin may call; `*.example.org` covers subdomains |
| `permissions.read` | | file globs the plugin may read (`~` is the home folder, `**` any depth) |
| `permissions.exec` | | command names the plugin may run, without a shell |
| `permissions.sessions` | | `"read"` to receive the Claude sessions |
| `permissions.memoryMb` | | memory limit, default 64, at most 256 |
| `maxUrgency` | | highest urgency the plugin may use: `blocking`, `problem`, `question`, `working` (default), `done`, `idle` |
| `priority` | | 0 to 100, default 50: order between plugins at the same urgency |
| `locales` | | language code to translation file |
| `activation` | | API v2: `startup` (started with Halo, needed for island items) or `onDemand` (default in v2: started when the bar needs it, stopped after 5 minutes without use) |
| `contributes` | | API v2: the commands and sources the plugin adds to the bar, see below |

The user sees every permission, command and source in plain words and accepts them at install time. An update that asks for more permissions, adds a command or a source, or raises the risk of a command is accepted again.

## Sandbox

On Windows, the plugin runs in its own process inside an AppContainer with no capabilities: no network, no access to the user's files, only its own folder (read) and its data folder (read and write). Everything else goes through Halo with the `host.*` calls below, checked against the manifest. A Job Object caps its memory, limits it to 10% of the CPU and ends it with Halo.

A plugin that crashes, stops answering, sends too much or exceeds its memory is stopped. Halo restarts it after 1 s, 5 s, then 30 s, and disables it after 3 failures in 10 minutes. Halo itself never goes down with a plugin.

Environment given to the process: `HALO_API=2`, `HALO_LANGUAGE` (for example `fr`), `HALO_PLUGIN_DATA` (its writable folder).

## Protocol

JSON-RPC 2.0 over stdin and stdout, one JSON object per line, UTF-8. A line is at most 256 KB. Anything written to stderr goes to Halo's plugin log.

### Halo to plugin

| Method | Kind | Params | Expected |
|---|---|---|---|
| `initialize` | request | `{ api, supported, haloVersion, language, granted }` | result `{}` within 5 s |
| `ping` | request | `{}` | result `{}` within 5 s, sent every 30 s |
| `action.invoke` | notification | `{ itemId, actionId }` | a button of the plugin was clicked |
| `sessions.changed` | notification | `{ sessions }` | only with `sessions: "read"`, at most once per second |
| `language.changed` | notification | `{ language }` | the user changed the language |
| `shutdown` | notification | `{}` | exit within 2 s |

### Plugin to Halo

| Method | Kind | Params | Result |
|---|---|---|---|
| `items.set` | notification | `{ items: [Item] }` | replaces all the items of the plugin |
| `items.remove` | notification | `{ ids: [string] }` | |
| `notify` | notification | `{ title, message?, icon?, tone? }` | a short confirmation, like "Done" |
| `log` | notification | `{ level, message }` | written to the plugin log |
| `host.http` | request | `{ method, url, headers?, body?, timeoutMs? }` | `{ status, headers, body }` |
| `host.read` | request | `{ path }` | `{ text }` |
| `host.exec` | request | `{ command, args?, timeoutMs? }` | `{ code, stdout, stderr }` |
| `host.store.get` | request | `{ key }` | `{ value }` |
| `host.store.set` | request | `{ key, value }` | `{}` |

At most 20 messages per second. Bodies, files and outputs are limited to 1 MB, text only. A refused call returns the error `-32001` (permission denied); a malformed one `-32602`; an unknown method `-32601`; a failed one `-32002`.

## Items

```json
{
	"id": "build-42",
	"template": "progress",
	"urgency": "working",
	"icon": "spinner",
	"tone": "neutral",
	"title": "Build #42",
	"meta": "web-app · main",
	"value": 0.42,
	"eta": 1767225600000,
	"actions": [{ "id": "open", "label": "Open", "style": "primary" }]
}
```

| Template | Fields | Shown |
|---|---|---|
| `status` | `icon`, `tone`, `title`, `meta`, `at` | a compact line, like a session |
| `progress` | `title`, `meta`, `value` (0 to 1), `eta` | a line with a progress bar |
| `list` | `title`, `rows` (8 at most: `icon`, `tone`, `title`, `meta`, `at`) | a section of the expanded view |
| `alert` | `tone`, `title`, `message`, `actions` | an alert, like a problem or a question |
| `metric` | `title`, `value` (0 to 1), `meta` | a bar next to the usage bars |

- **Icons**: `spinner`, `check`, `question`, `warn`, `shield`, `chat`, `plan`, `pause`, `dot`, `download`, `clock`.
- **Tones**: `neutral`, `accent`, `success`, `warning`, `danger`.
- **Actions**: 3 at most, `style` is `primary`, `secondary` or `ghost`. A click sends `action.invoke`.
- **Times** (`at`, `eta`) are Unix milliseconds.
- **Text** is plain text. Halo shortens what does not fit. A plugin has at most 16 items.
- **Urgency** above the plugin's `maxUrgency` is lowered to it. Claude sessions come first at the same urgency, then plugins by `priority`.

## Commands and sources (API v2)

A plugin declares in its manifest what it adds to the bar. The list is fixed by the manifest: at run time a plugin can only describe the parameters of a declared command, never add one.

```json
"contributes": {
	"commands": [
		{ "id": "restart", "title": { "key": "command.restart" }, "subtitle": "Cuts the service for a few seconds", "risk": "high" },
		{ "id": "status", "title": "Service status", "risk": "read" }
	],
	"sources": [{ "id": "runbooks", "title": "Runbooks", "keyword": "doc" }]
}
```

| Field | Rules |
|---|---|
| `commands` | 32 at most; `id` is letters, digits, `-` or `_` (32 characters at most) |
| `risk` | `read` (changes nothing: runs on Enter), `medium` (default: changes something that can be undone, the user confirms a summary with Enter), `high` (cannot be undone or cuts a service: the user types a phrase) |
| `sources` | 8 at most; `keyword` is 1 to 16 lowercase letters or digits |

In the bar, commands appear with Halo's own commands (`>`), and the results of every source appear in the mixed search, 3 at most per source, under Claude and the sessions. Typing the keyword and a space searches one source only, with all its results.

### Halo to plugin

| Method | Kind | Params | Expected |
|---|---|---|---|
| `command.complete` | request | `{ commandId, param, value, params }` | `{ suggestions: [{ value, title, subtitle?, icon? }] }` within 300 ms, 20 at most; sent 80 ms after the user stops typing |
| `command.preview` | request | `{ commandId, params }` | `{ summary, effect?, confirm? }` within 5 s: the summary shown before confirmation, the exact effect (for example the command that will run) and, for `high`, the phrase to type (the command id by default) |
| `command.invoke` | notification | `{ commandId, params, confirmation }` | sent only after the user pressed Enter and confirmed as the risk requires; `confirmation` is `null`, `"enter"` or `"phrase"` |
| `source.query` | request | `{ sourceId, query, limit }` | `{ results: [{ id, title, snippet?, meta?, icon? }] }` within 500 ms |
| `source.open` | notification | `{ sourceId, resultId }` | the user opened a result |

### Plugin to Halo

| Method | Kind | Params | |
|---|---|---|---|
| `commands.set` | notification | `{ commands: [{ id, params }] }` | the parameters of the declared commands, usually right after `initialize` |

A parameter is `{ name, title, type, required?, complete?, placeholder?, choices? }`:

- `type` is `text` (default), `choice` (with `choices: [{ value, title }]`), `number` or `toggle`;
- `complete: true` (text only) asks Halo to call `command.complete` while the user types;
- 8 parameters at most; Halo checks every value against these rules before asking for the preview, and the plugin receives exactly the values the user confirmed.

The confirmation is enforced by Halo: `command.invoke` cannot be triggered by the plugin, by a script or by Claude, only by the user in the bar.

## Translations

Any text field may be a translation reference instead of plain text:

```json
{ "title": { "key": "build.running", "params": { "count": 3 } } }
```

Halo looks the key up in the plugin's own locale files, in the user's language, then in English. The files use the same format as Halo's (`ui/locales/en.json`): nested keys, `{name}` parameters, plural objects with `one` and `other`.

## Install

```sh
claude-halo plugin install <folder | file.zip | https://…/plugin.zip> [--sha256 <hash>]
claude-halo plugin list
claude-halo plugin enable <id>
claude-halo plugin disable <id>
claude-halo plugin update <id>
claude-halo plugin remove <id>
```

Installing validates the manifest, shows the permissions, asks for confirmation and copies the plugin to Halo's data folder. Removing deletes the plugin and its data.

## Example

[`examples/hello-plugin`](../examples/hello-plugin) is a minimal plugin in Rust: it publishes a translated status item with a button, reacts to the click with a confirmation and keeps its counter with `host.store.set`. In the bar it adds three commands (one per risk level, with a parameter that completes names) and a source of greetings under the keyword `hello`.

```sh
cargo build --release -p hello-plugin
cp target/release/hello-plugin.exe examples/hello-plugin/plugin/
claude-halo plugin install examples/hello-plugin/plugin
```

A running Claude Halo loads, reloads or stops the plugin right away.
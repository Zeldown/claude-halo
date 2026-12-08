# Protocol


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
| `host.open` | request | `{ url }` | `{}`: opens an `http` or `https` address in the default browser |
| `host.store.get` | request | `{ key }` | `{ value }` |
| `host.store.set` | request | `{ key, value }` | `{}` |
| `host.secret.get` | request | `{ key }` | `{ value }` (`null` when absent) |
| `host.secret.set` | request | `{ key, value }` | `{}` |
| `host.secret.delete` | request | `{ key }` | `{}` |

Secrets (tokens, passwords) are kept in the system keychain (Windows Credential Manager), never in a file: a key is 1 to 64 characters among letters, digits, `-`, `_` and `.`, a value at most 4 KB. They are deleted with the plugin.

`host.exec` looks the command up on the `PATH` like a shell does on Windows, so a `.cmd` or `.bat` command works as well as an `.exe`. `host.exec` and `host.http` run in the background: a slow call never holds the plugin's other messages, and a plugin may have 4 of them in flight (Halo answers `busy` to a fifth). `host.open` is only accepted within 30 seconds after the user acted on the plugin (a command, a view action, an island button, a search result), once per action.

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

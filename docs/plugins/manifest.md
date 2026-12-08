# Manifest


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
| `permissions.network` | | a list of HTTPS hosts the plugin may call through `host.http` (`*.example.org` covers subdomains); in API v2, `true` gives the plugin full Internet access, directly and through `host.http`, and `false` none |
| `permissions.read` | | file globs the plugin may read (`~` is the home folder, `**` any depth) |
| `permissions.exec` | | command names the plugin may run, without a shell |
| `permissions.sessions` | | `"read"` to receive the Claude sessions |
| `permissions.memoryMb` | | memory limit, default 64, at most 256 |
| `maxUrgency` | | highest urgency the plugin may use: `blocking`, `problem`, `question`, `working` (default), `done`, `idle` |
| `priority` | | 0 to 100, default 50: order between plugins at the same urgency |
| `locales` | | language code to translation file |
| `activation` | | API v2: `startup` (started with Halo, needed for island items) or `onDemand` (default in v2: started when the bar needs it, stopped after 5 minutes without use) |
| `contributes` | | API v2: the commands, sources and views the plugin adds to the [bar](bar.md), and the [tools](tools.md) it gives to Claude |

The user sees every permission, command, source and view in plain words and accepts them at install time. An update that asks for more permissions, adds a command, a source or a view, or raises the risk of a command is accepted again.

## Translations

Any text field may be a translation reference instead of plain text:

```json
{ "title": { "key": "build.running", "params": { "count": 3 } } }
```

Halo looks the key up in the plugin's own locale files, in the user's language, then in English. The files use the same format as Halo's (`ui/locales/en.json`): nested keys, `{name}` parameters, plural objects with `one` and `other`.

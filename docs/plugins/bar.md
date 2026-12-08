# Bar

## Commands and sources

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

## Views

A view is a screen of the bar filled by the plugin with data, never HTML. Halo draws it with one of five templates, so every plugin looks like the rest of Halo. Views are declared in the manifest, 16 at most, and appear with the commands:

```json
"contributes": {
	"views": [{ "id": "services", "title": "Services", "subtitle": "Live state", "template": "table" }]
}
```

| Template | Fields of the view | Shown |
|---|---|---|
| `table` | `columns` (6 at most: `{ id, title, align?: "start" \| "end", width?: 1 to 4 }`), `rows` (200 at most: `{ id, cells: { <column>: text or { text, tone?, icon? } } }`) | a table; the user moves with ↑ ↓ and filters by typing |
| `list` | `items` (200 at most: `{ id, title, subtitle?, meta?, icon?, tone?, group?, detail? }`) | a list grouped by `group`; when items carry a `detail`, the selected one is shown on the right |
| `detail` | `detail`: `{ title, subtitle?, status?, fields: [{ label, value, tone? }], body? }` | one record, fields on a grid |
| `form` | `fields` (12 at most: a parameter, as for commands, plus its starting `value`) | a form; Tab moves, Ctrl+Enter sends |
| `log` | `lines` (500 kept: `{ text, at?, icon?, tone? }`) | a live log that follows the last line |

Every view may also carry `status` (`{ text, tone?, icon? }`, shown on top), `empty` (the text when there is nothing), `updatedAt` (Unix milliseconds, shown as "updated 12 s ago"), `busy` (a spinner) and `actions`.

An action is `{ id, title, risk?, row?, summary?, effect?, confirm? }`. The first action that can run is the Enter key, the others are in Ctrl+K. `row: true` (tables and lists) applies the action to the selected row. The risk is confirmed like a command: `read` runs at once, `medium` shows `summary` and `effect` and waits for Enter, `high` also asks for the phrase `confirm` (the action id by default). A form sends its values with the action, checked by Halo against the fields.

### Halo to plugin

| Method | Kind | Params | Expected |
|---|---|---|---|
| `view.open` | request | `{ viewId, params }` | `{ view }` within 5 s: the content of the view |
| `view.action` | notification | `{ viewId, actionId, rowId, values, confirmation }` | sent only after the user chose the action and confirmed as its risk requires |
| `view.closed` | notification | `{ viewId }` | the user left the view: stop updating it |

### Plugin to Halo

| Method | Kind | Params | |
|---|---|---|---|
| `view.update` | notification | `{ viewId, patch }` | replaces the given fields of an open view (for example `rows`, `status` or `updatedAt`) |
| `view.append` | notification | `{ viewId, lines }` | adds lines to an open `log` view |

A plugin started on demand stays running while one of its views is open. If it stops, the view says so and the user can open it again.

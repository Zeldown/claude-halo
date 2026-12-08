# Tools for Claude

A plugin can give tools to the Claude sessions that Halo starts itself: questions and tasks from the bar. Halo exposes them through its own MCP server (`halo`), so Claude sees them as `mcp__halo__<tool>`; sessions started in a terminal never see them.

```json
"contributes": {
	"tools": [
		{ "name": "status", "description": "State of the services, one line each.", "inputSchema": { "type": "object", "properties": {} }, "risk": "read" },
		{ "name": "restart", "description": "Restarts one service.", "inputSchema": { "type": "object", "properties": { "service": { "type": "string" } }, "required": ["service"] }, "risk": "medium" }
	]
}
```

| Field | Required | Meaning |
|---|---|---|
| `name` | yes | 1 to 32 letters, digits, `-` or `_`, unique in the plugin |
| `description` | yes | what the tool does, for Claude, 1 to 1000 characters |
| `inputSchema` | | a JSON Schema whose `type` is `object` (default: no parameter) |
| `risk` | | `read` (changes nothing) or `medium` (default: changes something reversible). `high` is refused: an irreversible action never goes to Claude |

At most 16 tools. Like commands, tools are accepted one by one at install, and an update that adds a tool or raises its risk asks again.

The name Claude sees is the last segment of the plugin id, an underscore, then the tool name: `dev.example.deploy` and `restart` give `deploy_restart`. When two plugins would give the same name, the first one wins.

## Who confirms

- **Questions** (read only) only get `read` tools, allowed without asking.
- **Tasks** get `read` and `medium` tools. A `medium` call always waits for the user in Halo, in the bar and the island, with the tool and its input, even when Claude Code was told to allow it: Halo asks itself when Claude Code did not.

## Halo to plugin

| Method | Kind | Params | Result |
|---|---|---|---|
| `tools.call` | request | `{ tool, input, callId, origin: { kind: "question" \| "task", id } }` | `{ content: [{ type: "text", text }], isError? }` |

The plugin answers within 60 seconds. Halo keeps the text parts only, joined by line breaks, and cuts them at 64 KB. An error answer, a timeout or a stopped plugin reaches Claude as an error result, never as a crash of the session.

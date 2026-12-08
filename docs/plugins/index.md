# Claude Halo plugins

A plugin adds its own items to the island (a running task, a review waiting for you, a build that failed, a progress bar, a metric next to the usage bars) and, since API v2, its own commands, search results and views to the bar, and tools to the Claude sessions Halo starts. Halo draws everything with its own templates and animations, so every plugin looks native. A plugin never sends HTML.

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

## Sandbox

On Windows, the plugin runs in its own process inside an AppContainer with no capabilities: no network, no access to the user's files, only its own folder (read) and its data folder (read and write). The network is all or nothing: a plugin granted `"network": true` gets the `internetClient` capability and reaches the Internet directly (useful for a TypeScript or Python program packed as one executable); any other plugin has no network of its own. Everything else goes through Halo with the `host.*` calls of the [protocol](protocol.md), checked against the manifest. A Job Object caps its memory, limits it to 10% of the CPU and ends it with Halo.

A plugin that crashes, stops answering, sends too much or exceeds its memory is stopped. Halo restarts it after 1 s, 5 s, then 30 s, and disables it after 3 failures in 10 minutes. Halo itself never goes down with a plugin.

Environment given to the process: `HALO_API=2`, `HALO_LANGUAGE` (for example `fr`), `HALO_PLUGIN_DATA` (its writable folder).

## Install

From Halo: **Settings, Plugins, Discover** lists the plugins of the enabled registries; **Install** shows what the plugin asks for and its signature before anything is copied. From a terminal:

```sh
claude-halo plugin install <file.haloplugin | https://…/plugin.haloplugin | folder> [--sha256 <hash>]
claude-halo plugin list
claude-halo plugin enable <id>
claude-halo plugin disable <id>
claude-halo plugin update <id>
claude-halo plugin check
claude-halo plugin remove <id>
```

Installing verifies the package (see [Distribution](distribution.md)), validates the manifest, shows the permissions, asks for confirmation and copies the plugin to Halo's data folder. A folder is only accepted in developer mode. Removing deletes the plugin, its data, its log and its secrets.

## Example

[`examples/hello-plugin`](https://github.com/Zeldown/claude-halo/tree/main/examples/hello-plugin) is a minimal plugin in Rust: it publishes a translated status item with a button, reacts to the click with a confirmation and keeps its counter with `host.store.set`. In the bar it adds three commands (one per risk level, with a parameter that completes names), a source of greetings under the keyword `hello` and a table of greetings by language, whose row action updates the view. For Claude it offers a `translate` tool (read) and a `wave` tool (medium).

```sh
cargo build --release -p hello-plugin
cp target/release/hello-plugin.exe examples/hello-plugin/plugin/
claude-halo plugin install examples/hello-plugin/plugin   # developer mode
claude-halo plugin pack examples/hello-plugin/plugin --key author.key --out dist
```

A running Claude Halo loads, reloads or stops the plugin right away.

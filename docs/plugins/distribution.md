# Distribution

## Package

A plugin is shipped as a `.haloplugin` file: a zip of the plugin folder plus three files written by `claude-halo plugin pack`.

| File | Content |
|---|---|
| `MANIFEST.sha256` | one line per file of the plugin: its SHA-256, two spaces, its path with `/`, sorted by path |
| `MANIFEST.sig` | the [minisign](https://jedisct1.github.io/minisign/) signature (ed25519) of `MANIFEST.sha256` by the author's key |
| `publisher.key` | the author's public key, minisign format |
| `publisher.rotation` | optional, see [Changing keys](#changing-keys) |

Before copying anything, Halo checks the signature, then that `MANIFEST.sha256` lists exactly the files of the package with the right hashes: a missing, added or changed file is refused. A package downloaded from a registry must also match the SHA-256 and the key listed in the index.

## Keys

```sh
claude-halo plugin keygen author.key          # writes author.key (secret) and author.pub (public)
claude-halo plugin validate path/to/plugin    # manifest and permissions, as Halo will show them
claude-halo plugin pack path/to/plugin --key author.key --out dist
```

The first install pins the author's key. Every update of that plugin must be signed by the same key, whatever the registry it comes from.

### Changing keys

Sign the new public key with the old secret key, then ship the result with the next package:

```sh
claude-halo plugin keygen new.key
claude-halo plugin rotate author.key --to new.pub > rotation.sig
claude-halo plugin pack path/to/plugin --key new.key --rotation rotation.sig --out dist
```

Halo accepts the new key only when `publisher.rotation` is a valid signature of it by the pinned key, then pins the new one.

## Registries

A registry is an `index.json` served over HTTPS with its minisign signature next to it (`index.json.minisig`). Halo reads every enabled registry once a day (with `ETag`), checks the signature with the key pinned when the registry was added, then lists its plugins in **Settings, Plugins, Discover**.

```json
{
	"format": 1,
	"plugins": [
		{
			"id": "dev.example.deploy",
			"name": "Deploy",
			"description": "Deploy and roll back services.",
			"author": "Example",
			"homepage": "https://github.com/example/halo-deploy",
			"versions": [
				{
					"version": "1.2.0",
					"api": 2,
					"url": "https://github.com/example/halo-deploy/releases/download/v1.2.0/dev.example.deploy-1.2.0.haloplugin",
					"sha256": "…",
					"size": 734003,
					"key": "RWQ…",
					"haloMin": "0.3.0",
					"permissions": { "exec": ["kubectl"] },
					"maxUrgency": "working",
					"contributes": { "commands": [], "tools": [] }
				}
			]
		}
	]
}
```

Halo offers the newest version whose `api` it supports and whose `haloMin` it meets. The packages stay in the authors' own releases: the index only points to them.

The official registry, [`Zeldown/claude-halo-plugins`](https://github.com/Zeldown/claude-halo-plugins), is enabled by default and can be turned off. Its key is built into Halo. To publish there, open a pull request that adds `index/<id>.json`; its CI downloads the package, checks its hash, its signature and its manifest against the summary, and a person reviews the first version of every plugin and every version that asks for more. A private registry is added in **Settings, Plugins, Registries** with its address and its public key, which is pinned.

## Updates

Once a day, Halo compares the installed plugins with their registry.

- An update that asks for nothing more (same or fewer permissions, no new command, source, view or tool, no higher risk) and is signed by the pinned key is installed on its own; the plugin restarts and the island says so briefly.
- An update that asks for more waits: **Settings, Plugins** shows the new version with the new permissions marked **New**, and the installed version keeps running until you accept.

## Developer mode

**Settings, Plugins, Developer mode** lets Halo load an unsigned plugin folder, on this PC only (**Local folder**, or `claude-halo plugin install <folder>`). Load it again after each change. A folder never replaces a plugin whose key is pinned.

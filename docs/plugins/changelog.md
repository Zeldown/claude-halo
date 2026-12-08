# Changelog

Within an API version, Halo only adds optional fields and methods. A removal only comes with a new API number, and Halo keeps loading the older versions.

## API v2

- **Host**: `host.open`; `host.exec` finds `.cmd` and `.bat` commands; slow `host.exec` and `host.http` calls no longer hold the plugin's other messages.
- **Tools for Claude**: `contributes.tools`, `tools.call`.
- **Secrets**: `host.secret.get`, `host.secret.set`, `host.secret.delete`, kept in the system keychain.
- **Distribution**: signed `.haloplugin` packages, pinned author keys, registries, automatic updates that ask for nothing more.
- **Views**: `contributes.views`, `view.open`, `view.update`, `view.append`, `view.action`, `view.closed`; `"network": true`.
- **Commands and sources**: `activation`, `contributes.commands`, `contributes.sources`, `commands.set`, `command.complete`, `command.preview`, `command.invoke`, `source.query`, `source.open`.

## API v1

- Island items, `notify`, `log`, `host.http`, `host.read`, `host.exec`, `host.store.get`, `host.store.set`.

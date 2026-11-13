# Asset Provenance

Do not copy original assets without recording:

- original path
- upstream commit
- SHA256
- license basis
- target path
- reason for inclusion

Use `scripts/update_asset_manifest.py` once assets are imported.

`upstream.lock` names two commits. `last_reviewed_commit` is the last upstream
commit whose behavior the port fully covers. `source_commit` (default:
`last_reviewed_commit`) is the commit the `upstream/Diablo4Companion`
submodule, the copied assets and the locale catalogues come from. It can be
newer while parity work is still open. The script refuses to run unless the
submodule is checked out at `source_commit`. An item whose bytes did not change
keeps the `upstream_commit` it was recorded with. A changed or new item is
stamped with `source_commit` and must be byte-identical to its submodule
source.

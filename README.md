# systemd for OpenIDEA

Unofficial systemd support for [OpenIDEA](https://openidea.ai): highlighting, directive documentation, completion, cross-file unit navigation, validation, `systemd-analyze verify`, project structure and dependency reports for unit, drop-in and networkd files.

> **Disclaimer**
>
> This project is an independent, community-made plugin. It is **not affiliated
> with, endorsed by, sponsored by, or supported by the systemd project, its
> contributors, Microsoft, or OpenIDEA.** All trademarks belong to their respective owners.
>
> The plugin is provided as-is under the MIT licence (see [`LICENSE`](LICENSE)),
> without warranty of any kind.

- **Plugin id:** `lfuelling.systemd`
- **Publisher:** `lfuelling`
- **Version:** 1.0.0
- **Minimum OpenIDEA API:** 1.26 (`engines.openidea = "^1.26"`)

## Requirements

- OpenIDEA with plugin API 1.26 or newer.
- Optional external tool, used only when installed and granted:
  - `systemd-analyze` or `systemd-lsp` for the verify command. `systemd-analyze` is preferred; `systemd-lsp` is used when `systemd-analyze` is not available or not granted. Only these two program names are used; alternative executable paths can be chosen for their `process:` grants under Settings › Plugins.

The plugin itself is a sandboxed WebAssembly component and has no runtime
dependency on systemd or Linux.

## Installation

From a marketplace:

1. Open **Settings › Plugins › Available**.
2. Add the marketplace `index.json` URL.
3. Install **systemd** and accept the capability page.

From a package file:

1. Download `lfuelling.systemd-<version>.oiplugin`.
2. Open **Settings › Plugins › Install Plugin from Package File…** and select it.
3. Review and accept the capabilities.

For development, link the checkout instead of installing it:

```sh
openidea-plugin link .
```

## Supported files

- Unit files: `.service`, `.socket`, `.timer`, `.mount`, `.automount`,
  `.swap`, `.path`, `.slice`, `.target`, `.device`, `.scope`.
- Drop-ins: `.conf` files in `*.service.d/`, `service.d/` and the other unit
  drop-in directories.
- networkd files: `.network`, `.link`, `.netdev` and their drop-in directories.

`.service`, `.socket`, `.timer` and `.conf` are detected as the built-in INI
language by OpenIDEA; the plugin registers its providers for `ini` as well and
only activates them on systemd-looking paths. The other unit extensions and
networkd files use the plugin's own languages. Ansible/Jinja templates
(`*.service.j2`, `*.network.j2`, …) are handled on the outer `jinja` document,
ignoring the blanked virtual documents created for injected underlying
languages.

## Features

- **Highlighting and structure**: sections, directives, values, specifiers and
  comments in plugin languages, plus semantic highlighting for INI-detected
  unit files. Folding, outline and File Structure show sections and directives.
- **Hover documentation**: built-in systemd directive catalogue generated from
  the systemd 263 man pages, with section, man-page link, value type and
  repeatability. Section, unit and specifier documentation is included.
- **Completion**: sections, directives valid in the current section, enum and
  boolean values, project unit names, common system units and `%` specifiers.
- **Navigation**: go-to-definition and document links for unit references
  (`After=`, `Requires=`, `WantedBy=`, `Unit=`, `Service=`, `Also=`, …),
  aliases, template instances, file paths (`EnvironmentFile=`, `WorkingDirectory=`,
  `ExecStart=`, …) and HTTP(S) links in `Documentation=`. A project index backs
  cross-file navigation and Find Usages.
- **Validation**: malformed lines and sections, unknown sections/directives with
  typo suggestions, directives in the wrong section, wrong unit-type sections,
  missing type sections, duplicate single-value directives, invalid booleans,
  enum values, time spans, byte sizes, percentages, file modes, signals,
  integers and unit names, plus unknown specifiers. Validation can be tuned
  with settings.
- **systemd-analyze verify**: runs `systemd-analyze verify`, or `systemd-lsp`
  when `systemd-analyze` is unavailable, shows the report in a **systemd Verify**
  terminal that stays open and publishes its findings as diagnostics with the
  tool's name as the source. The tool is invoked directly (no shell). A focused
  unit is verified on its own; otherwise all indexed unit files are passed,
  bounded by `systemd.index.maxFiles`. Drop-ins, templates and non-unit files
  are rejected as direct targets—verify their parent unit instead.
- **Project structure and dependencies**: lists units by type, drop-ins and
  network files; shows a dependency tree for the focused unit or all units.
- **Search and Run Anything**: Search Everywhere categories for units,
  directives and commands, plus `systemd …` Run Anything entries.

## Commands

| Command | What it does |
| --- | --- |
| `systemd.verify` | Run `systemd-analyze verify` (or `systemd-lsp`) in the **systemd Verify** terminal on the focused unit or all indexed project unit files |
| `systemd.structure` | Show detected systemd project structure |
| `systemd.dependencies` | Show dependencies of the focused unit or all units |
| `systemd.refresh-index` | Rebuild the unit index |
| `systemd.open-unit` | Open a unit file by name or path |
| `systemd.docs` | Show documentation for a directive, section or specifier |

## Settings

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `systemd.analyze.executable` | string (`systemd-analyze` or `systemd-lsp`) | `systemd-analyze` | Verify program name; `systemd-analyze` falls back to `systemd-lsp` when unavailable or not granted |
| `systemd.index.maxFiles` | integer | `2000` | Maximum files scanned for the unit index |
| `systemd.diagnostics.unknownDirectives` | boolean | `true` | Report unknown sections, directives and values |

Only the two declared program names can be configured. Arbitrary programs cannot
be granted. To use a non-default installation path, select the executable for
`process:systemd-analyze` or `process:systemd-lsp` under **Settings › Plugins**;
the plugin still invokes the declared program name so the grant applies.

## Capabilities

Required: `project.read`, `editor.read`.

Optional: `process:systemd-analyze`, `process:systemd-lsp`, `events`.

Why each is needed:

- `project.read` – read unit files, drop-ins and network files to build the unit
  index, resolve references and publish verify diagnostics.
- `editor.read` – access the focused/open editor path and metadata (for example
  for verify, dependency focus and Run Anything) and documents supplied by the
  host to highlighting, completion, hover and navigation providers.
- `process:systemd-analyze` – only when you run the verify command.
- `process:systemd-lsp` – only when you run the verify command and
  `systemd-analyze` is not available or not granted, or when it is selected in
  settings.
- `events` – clear cached project state and verify diagnostics when a project
  closes; verify diagnostics are also cleared when the plugin is deactivated.

The plugin does not store data. External processes only run after you grant
them.

## Development

```sh
rustup target add wasm32-wasip2
cargo test
openidea-plugin build .
openidea-plugin check .
```

## Publishing

The plugin id must live under the publisher namespace (`lfuelling.systemd` for publisher `lfuelling`). If you publish under another name, change `id`, `authors` and the README references consistently.

```sh
# once; keep the key secret
openidea-plugin keygen lfuelling.key

openidea-plugin build .
openidea-plugin pack . --key lfuelling.key --publisher lfuelling
openidea-plugin index dist/ --publisher lfuelling --name "lfuelling" --key lfuelling.key
```

Upload `index.json` and the generated `.oiplugin` files to any static host and
share the index URL. For a new release, bump the version in `plugin.toml` and
`Cargo.toml`, rebuild, repack and re-index.

## Licence

MIT. See [`LICENSE`](LICENSE).

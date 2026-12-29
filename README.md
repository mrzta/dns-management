# OpsDesk NS

**[Download the latest version for Windows](https://github.com/mrzta/dns-management/releases/latest/download/OpsDeskNs-Setup-x64.exe)** ([what's new](https://github.com/mrzta/dns-management/releases/latest))

Part of [OpsDesk](https://opsdesk.tools).

A Windows app for managing Cloudflare domains safely. Paste your Cloudflare key once, and your domains, records and everything else your key can reach load by themselves.

- **Records:** add, edit, delete, filter, export, and search across all domains.
- **Undo:** record, setting and DNSSEC changes can be undone from History. Every change is logged on your PC before it is sent, and if it can't be logged, it isn't made. Changes made from the advanced "All features" page are logged but can't be undone automatically.
- **Restore:** the app keeps local copies of each domain's records, shows what changed, and can go back. The copies also open offline.
- **Health:** plain explanations of common problems, such as missing email protection or an exposed server, with fixes where they are safe.
- **All Cloudflare features:** a searchable list of the operations in Cloudflare's API. When your key lacks access, it names the permission to add. Plans, payments and domain purchases are left out on purpose.
- **Sample data:** try everything without a key.

This is an independent project. It isn't made or endorsed by Cloudflare.

## Install and update

[Download the installer](https://github.com/mrzta/dns-management/releases/latest/download/OpsDeskNs-Setup-x64.exe) and run it. It doesn't need administrator rights. Prefer no installer? Unpack [the zip](https://github.com/mrzta/dns-management/releases/latest/download/OpsDeskNs-x64.zip) and run `OpsDeskNs.exe`. Needs 64-bit Windows 10 (version 2004) or later.

Your version is always shown at the top of the app. It checks GitHub for a newer one when it starts and every few hours, and updates in one click. It only accepts releases from this page, and checks each download against the fingerprint GitHub lists. The Microsoft Store version leaves updates to the Store and never contacts GitHub.

## Your key

The app stores your key in Windows Credential Locker and sends it only to `api.cloudflare.com`. Use an API token limited to your domains (the "Edit zone DNS" template) rather than a Global API Key. See [PRIVACY.md](PRIVACY.md).

## Use it with an AI assistant (optional)

`opsdesk-ns-mcp.exe` is an MCP server. The assistant can look at your DNS and basic settings. For every change, and for viewing anything that could include secrets, a Windows confirmation asks you first. It can't delete domains.

```json
{ "mcpServers": { "dns": { "command": "C:\\Users\\you\\AppData\\Local\\Programs\\OpsDesk NS\\opsdesk-ns-mcp.exe" } } }
```

With the Microsoft Store version, the command is just `"opsdesk-ns-mcp.exe"`.

Connect in the app first: the server uses the key the app saved. Use `"args": ["--sample"]` to try it with sample data, or `"args": ["--key-file", "C:\\path\\to\\file"]` for a different key.

The confirmation protects you from an assistant that uses this server. It can't stop one that can also run programs, read your files or control your screen, because that assistant could use your key directly. Give such assistants a separate key with few permissions.

## Build

Needs Rust, the .NET 11 SDK and the Visual Studio C++ build tools.

```powershell
git config core.hooksPath .githooks
dotnet build app -c Release
```

| Folder | What it is |
|---|---|
| `core/` | Rust engine: Cloudflare API, validation, history, copies, MCP server |
| `app/` | WinUI 3 app |
| `tools/` | Generators for the feature list, icons and notices, and the release script |
| `.githooks/` | Blocks commits and pushes that contain keys or private data |

Test with `cargo test` in `core/`, `pwsh app/test-ui.ps1` `pwsh app/test-mcp.ps1`, `pwsh tools/test-install.ps1 -Kind exe`, `pwsh tools/test-update.ps1` and `sh .githooks/test.sh`. They use a pretend account and never touch Cloudflare.

Debug builds read `cfkey.txt` from this folder if it exists. Release builds never do.

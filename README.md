# OpsDesk NS

**Coming soon to the Microsoft Store**, which will also keep it up to date. The newest build is always here: **[download the installer](https://github.com/mrzta/dns-management/releases/latest/download/OpsDeskNs-Setup-x64.exe)** ([what's new](https://github.com/mrzta/dns-management/releases/latest)).

Part of [OpsDesk](https://opsdesk.tools).

A Windows, Android and Ubuntu app for managing Cloudflare domains safely. Paste your Cloudflare key once, and your domains, records and everything else your key can reach load by themselves.

- **Records:** add, edit, delete, filter, export, and search across all domains.
- **Several records at once:** delete them, change the proxy or TTL, or copy them to another domain. You see every change first, they happen together, and one click undoes them all.
- **Email setup:** adds the records Google Workspace or Microsoft 365 needs, and keeps the ones you already have where they fit.
- **Alerts:** tells you when records were changed outside the app, and what changed. It checks when you open the app and every 15 minutes while it's open.
- **Overview:** all your accounts on one page, with what needs attention and what changed recently.
- **Undo:** record, setting and DNSSEC changes can be undone from History. Every change is logged on your PC before it is sent, and if it can't be logged, it isn't made. Changes made from the advanced "All features" page are logged but can't be undone automatically.
- **Restore:** the app keeps local copies of each domain's records, shows what changed, and can go back. The copies also open offline. Copies and history are encrypted for your Windows user.
- **Health:** plain explanations of common problems, such as missing email protection or an exposed server, with fixes where they are safe.
- **All Cloudflare features:** a searchable list of the operations in Cloudflare's API. When your key lacks access, it names the permission to add. Plans, payments and domain purchases are left out on purpose.
- **Several accounts:** save a key for each Cloudflare account and switch between them. Each keeps its own history and copies, and has its own name and colour, shown in every confirmation.
- **Accessible:** works with only a keyboard, and is checked against Microsoft's accessibility rules on every update.
- **Sample data:** try everything without a key.
- **Android:** the same features and the same look on a phone or tablet, except the AI assistant server.
- **Ubuntu:** the same features in Ubuntu's own style. It follows your light or dark setting and accent colour.

This is an independent project. It isn't made or endorsed by Cloudflare.

## Install and update

Get OpsDesk NS from the Microsoft Store as soon as it's approved. The Store installs updates by itself. New builds appear on the [releases page](https://github.com/mrzta/dns-management/releases/latest) first. Needs 64-bit Windows 10 (version 2004) or later.

Your version is always shown at the top of the app. Click it to open the Store.

**Android:** needs Android 8 or later. The app isn't on Google Play. Download `OpsDeskNs-android.apk` from the [releases page](https://github.com/mrzta/dns-management/releases/latest) on your phone and open it. Tap the version at the top of the app to look for a newer one.

**Ubuntu:** get it from the [Snap Store](https://snapcraft.io/opsdesk-ns), in the App Center or with:

```bash
sudo snap install opsdesk-ns
```

It then updates by itself. Your key is protected by Ubuntu's "Login" keyring, which opens when you log in with your password. If your PC logs in by itself, Ubuntu may ask for that password when you open the app. It brings its own copy of the newest GNOME libraries, so it looks and works the same on every Ubuntu that runs snaps. 64-bit Intel or AMD only. The newest build is also on the [releases page](https://github.com/mrzta/dns-management/releases/latest) as `OpsDeskNs-ubuntu.snap`. Install that one with `sudo snap install --dangerous ./OpsDeskNs-ubuntu.snap`, which only means that it doesn't come from the store and won't update itself.

## Your key

The app stores your key in Windows Credential Locker, or encrypted with a key from the phone's keystore (Android) or a secret from your keyring (Ubuntu), and sends it only to `api.cloudflare.com`. Use an API token limited to your domains (the "Edit zone DNS" template) rather than a Global API Key. See [PRIVACY.md](PRIVACY.md).

## Use it with an AI assistant (optional)

`opsdesk-ns-mcp.exe` is an MCP server. The assistant can look at your DNS and basic settings. For every change, and for viewing anything that could include secrets, a Windows confirmation asks you first. It can't delete domains.

```json
{ "mcpServers": { "dns": { "command": "C:\\Users\\you\\AppData\\Local\\Programs\\OpsDesk NS\\opsdesk-ns-mcp.exe" } } }
```

With the Microsoft Store version, the command is just `"opsdesk-ns-mcp.exe"`.

Connect in the app first: the server uses the key the app saved. With several accounts saved, add `"args": ["--account", "Name shown in the app"]`, so changes never go to the wrong one. Use `"args": ["--sample"]` to try it with sample data, or `"args": ["--key-file", "C:\\path\\to\\file"]` for a different key.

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
| `android/` | Android app (Kotlin and Compose), drawn to look like the Windows one |
| `ubuntu/` | Ubuntu app (Rust, GTK 4 and libadwaita), packed as a snap |
| `tools/` | Generators for the feature list, icons and notices, and the release script |
| `.githooks/` | Blocks commits and pushes that contain keys or private data |

The Android app needs JDK 21 or later, the Android SDK and NDK (`ANDROID_HOME`, `ANDROID_NDK_HOME`) and `cargo install cargo-ndk`:

```powershell
bash android/core.sh
android/gradlew -p android :app:assembleTrial
python android/test-ui.py android/app/build/outputs/apk/trial/app-trial.apk   # with an emulator running
```

The Ubuntu app needs Ubuntu 26.04 or later, Rust, `libadwaita-1-dev` and snapcraft: `bash ubuntu/pack.sh`. `ubuntu/test-ui.py` tries the installed snap, on the small desktop that `ubuntu/desktop.sh` makes.

Test with `cargo test` in `core/`, `pwsh app/test-ui.ps1`, `pwsh app/test-accessibility.ps1`, `pwsh app/test-mcp.ps1`, `pwsh tools/test-install.ps1 -Kind exe` and `sh .githooks/test.sh`. They use a pretend account and never touch Cloudflare.

Debug builds read `cfkey.txt` from this folder if it exists. Release builds never do.

## Licence

OpsDesk NS is open source under the [MIT License](LICENSE): you may use, change and share it, also in your own products, as long as you keep the licence text. The software it includes keeps its own licences, listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) for Windows, and in `licences.txt` for [Android](android/app/src/main/assets/licences.txt) and [Ubuntu](ubuntu/licences.txt).

Found a problem, or want to change something? Open an [issue](https://github.com/mrzta/dns-management/issues) or a pull request. Turn on the checks in `.githooks` first (see Build), so a key never ends up in a commit.

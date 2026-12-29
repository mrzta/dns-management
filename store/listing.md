# Store listing

**Name:** OpsDesk NS
**Category:** Developer tools
**Price:** Free
**Website:** https://opsdesk.tools
**Privacy policy:** https://github.com/mrzta/dns-management/blob/main/PRIVACY.md
**Support:** https://github.com/mrzta/dns-management/issues
**Logo:** store-logo-300.png
**Screenshots:** screenshots/

## Short description

Manage your Cloudflare domains and DNS records safely, with undo.

## Description

Requires a Cloudflare account. No account? Choose "Try with sample data" to look around.

OpsDesk NS (short for name server) makes changing DNS less scary. Paste your Cloudflare key once and your domains load by themselves.

- Add, edit, delete and search DNS records across all your domains
- Change or copy several records at once, and undo them together
- Set up email for Google Workspace or Microsoft 365
- See when records were changed outside the app
- Use several Cloudflare accounts, each with its own colour and history, and see them all on one page
- Undo record, DNSSEC and setting changes
- Go back to an earlier copy of a domain's records, after seeing exactly what will change
- Get plain explanations of common problems, such as missing email protection
- See which Cloudflare features your key can use, and which permission unlocks the rest
- Let an AI assistant help through the built-in MCP server, which asks you before every change

Your key is kept in Windows Credential Locker and sent only to Cloudflare. The app collects no data.

OpsDesk NS is an independent app. It isn't made or endorsed by Cloudflare. Cloudflare is a trademark of Cloudflare, Inc.

## Search terms

Don't use "Cloudflare" here; it's their trademark.

dns, domains, dns records, nameserver, dnssec, dmarc, opsdesk

## Age rating answers

Answer No to every question. In particular, nothing can be bought in the app: a test in `core/tests/client.rs` keeps Cloudflare's paid actions out. Check these again if the app changes.

## Notes for certification

No account is needed for testing. On the first screen, choose "Just looking? Try with sample data". Everything works there, including adding, editing, deleting, undo and restore, and nothing real is changed.

runFullTrust: this is a WinUI 3 desktop app that calls its own native library (dnscore.dll). It also includes a command-line MCP server, opsdesk-ns-mcp.exe, which shows a standard Windows dialog for approval. Neither is possible in a sandboxed app.

# Privacy

OpsDesk NS collects nothing. It has no analytics, ads, accounts or servers of its own.

- **Your Cloudflare key**, and your Cloudflare login email if you use a Global API Key, are stored in Windows Credential Locker and sent only to `api.cloudflare.com` over HTTPS. If you use a Microsoft account, Windows may sync Credential Locker between your own devices.
- **Checking for updates:** the version from GitHub asks `api.github.com` whether there is a newer release, when it starts and every few hours, and downloads it from GitHub if you choose to update. Like any website, GitHub sees your internet address. Your key and DNS data are never sent there. The Microsoft Store version doesn't do this; the Store updates it.
- **Copies of your DNS records and your change history** are stored on your PC in your user profile, so you can undo and restore. They aren't encrypted by the app. Earlier values are kept only for DNS records, DNSSEC and zone settings, because other features can include secrets.
- **Removing your data:** open "Your key" in the app to remove the key, and to delete the local copies and history.

- **Uninstalling** the Microsoft Store version also deletes the local copies and history. To be sure the key is gone, remove it in the app first.

Questions: [open an issue](https://github.com/mrzta/dns-management/issues). Don't include your key.

Cloudflare handles the requests the app sends under [its own privacy policy](https://www.cloudflare.com/privacypolicy/).

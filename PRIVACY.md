# Privacy

OpsDesk NS collects nothing. It has no analytics, ads, accounts or servers of its own.

- **Your Cloudflare key**, and your Cloudflare login email if you use a Global API Key, are stored in Windows Credential Locker and sent only to `api.cloudflare.com` over HTTPS. If you use a Microsoft account, Windows may sync Credential Locker between your own devices. On Android they are encrypted with a key that never leaves the phone's keystore, and are left out of backups. On Ubuntu they are encrypted with a secret that your keyring keeps for this app.
- **Updates** come from the Microsoft Store and the Snap Store, or on Android from the releases page, which opens in your browser. The app itself connects only to Cloudflare.
- **Copies of your DNS records and your change history** are stored on your PC in your user profile, or in the app's private folder on Android and Ubuntu, so you can undo and restore. From version 1.4 the app encrypts them with Windows data protection, so other people who use the PC, or have its disk, can't read them. Programs running as you still can. On Android and Ubuntu they are always encrypted. Older versions didn't encrypt them, and 1.4 converts what they saved. Earlier values are kept only for DNS records, DNSSEC and zone settings, because other features can include secrets.
- **Removing your data:** open "Accounts" in the app to remove a key, and to delete that account's local copies and history.
- **Uninstalling** the Microsoft Store version also deletes the local copies and history, and uninstalling the Android app deletes everything it saved. When you remove the snap, Ubuntu may keep an encrypted copy for a month: `snap forget` deletes it, and `snap remove --purge` doesn't make one. On Windows, remove the key in the app first to be sure it's gone.

Questions: [open an issue](https://github.com/mrzta/dns-management/issues). Don't include your key.

Cloudflare handles the requests the app sends under [its own privacy policy](https://www.cloudflare.com/privacypolicy/).

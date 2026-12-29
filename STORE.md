# Publishing to the Microsoft Store

Submit the **MSIX**. The Store signs it, so it needs no certificate and shows no warnings. The EXE installer is for the website and GitHub: the Store only accepts an EXE that is already signed with a certificate from a trusted authority and hosted at a permanent web address.

## Once

1. In [Partner Center](https://partner.microsoft.com/dashboard), reserve the name **OpsDesk NS**.
2. Open Product identity and compare it with `store/identity.json` on your PC. Git ignores that file. If it's missing, create it:

   ```json
   { "Name": "...", "Publisher": "CN=...", "PublisherDisplayName": "..." }
   ```

## Every release

Users get the app and its updates from the Microsoft Store.

Every push to `main` builds and tests the app on GitHub, and saves the EXE installer and the Store package (`.msixupload`) as a **draft** on the [releases page](https://github.com/mrzta/dns-management/releases). Only people who can change this repository see drafts. The last version number goes up by itself. To raise the first two, change `Version` in `app/DnsManagement.csproj`. To push without building, put `[skip ci]` in the commit message.

To update the Store, download the `.msixupload` from the newest draft and submit it in Partner Center. Under device families, keep only Windows Desktop. The texts are in [store/listing.md](store/listing.md), and the images are in `store/`.

GitHub reads the publisher details from the `STORE_IDENTITY` secret, which holds the contents of `store/identity.json`.

## On your own PC (optional)

`pwsh tools/store.ps1` builds the package, and `pwsh tools/certify.ps1` runs Microsoft's certification test on it. The test needs administrator permission.

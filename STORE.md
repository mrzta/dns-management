# Publishing to the Microsoft Store and the Snap Store

Submit the **MSIX**. The Store signs it, so it needs no certificate and shows no warnings. The EXE installer is for the website and GitHub: the Store only accepts an EXE that is already signed with a certificate from a trusted authority and hosted at a permanent web address.

## Once

1. In [Partner Center](https://partner.microsoft.com/dashboard), reserve the name **OpsDesk NS**.
2. Open Product identity and compare it with `store/identity.json` on your PC. Git ignores that file. If it's missing, create it:

   ```json
   { "Name": "...", "Publisher": "CN=...", "PublisherDisplayName": "..." }
   ```

## Every release

Every push to `main` builds and tests the app on GitHub, then waits for the owner to click **Approve** on the [Actions page](https://github.com/mrzta/dns-management/actions). Approving publishes a [release](https://github.com/mrzta/dns-management/releases) with the EXE installer, the Store package (`.msixupload`) the Android app (`OpsDeskNs-android.apk`) and the Ubuntu app (`OpsDeskNs-ubuntu.snap`). The last version number goes up by itself. To raise the first two, change `Version` in `app/DnsManagement.csproj`. To push without releasing, put `[skip ci]` in the commit message.

So GitHub is usually ahead of the Store. To update the Store, download the `.msixupload` from the [latest release](https://github.com/mrzta/dns-management/releases/latest) and submit it in Partner Center. Under device families, keep only Windows Desktop. The texts are in [store/listing.md](store/listing.md), and the images are in `store/`.

GitHub reads the publisher details from the `STORE_IDENTITY` secret, which holds the contents of `store/identity.json`.

The Android app is signed with the secrets `ANDROID_KEYSTORE` (a PKCS #12 file as base64) and `ANDROID_KEYSTORE_PASSWORD` of the `release` environment, which are only readable after you approve. Phones refuse an update signed with another key, so keep a copy of it somewhere safe. Without exactly that key, nothing is published.

## Snap Store

The Ubuntu app goes to the [Snap Store](https://snapcraft.io) as **opsdesk-ns**. Every build runs the store's own checks (`review-tools`), so nothing in it should need a review by hand. If a change ever does, the build fails.

On any Ubuntu PC, once:

```bash
sudo snap install snapcraft --classic
snapcraft login                  # opens your browser, with your Ubuntu One account
snapcraft register opsdesk-ns
```

For every version you want in the store:

```bash
wget https://github.com/mrzta/dns-management/releases/latest/download/OpsDeskNs-ubuntu.snap
snapcraft upload --release=stable OpsDeskNs-ubuntu.snap
```

The store takes the name, texts and icon from the snap (`ubuntu/snap/snapcraft.yaml`). Category and pictures are set once on the listing page, see [store/snap.md](store/snap.md). People who install from the store get new versions by themselves, a few hours after you upload them.

## On your own PC (optional)

`pwsh tools/store.ps1` builds the package, and `pwsh tools/certify.ps1` runs Microsoft's certification test on it. The test needs administrator permission.

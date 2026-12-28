# Publishing to the Microsoft Store

Submit the **MSIX**. The Store signs it, so it needs no certificate and shows no warnings. The EXE installer is for the website and GitHub: the Store only accepts an EXE that is already signed with a certificate from a trusted authority and hosted at a permanent web address.

## Once

1. In [Partner Center](https://partner.microsoft.com/dashboard), reserve the name **OpsDesk DNS**.
2. Open Product identity and compare it with `store/identity.json` on your PC. Git ignores that file. If it's missing, create it:

   ```json
   { "Name": "...", "Publisher": "CN=...", "PublisherDisplayName": "..." }
   ```

## Every release

1. Raise the version in `app/DnsManagement.csproj`, `core/Cargo.toml` and `app/Package.appxmanifest`. In the last one, the first number can't be 0 and the last must be 0, such as `1.2.0.0`.
2. Build and test:

   ```powershell
   pwsh tools/store.ps1
   ```

   ```powershell
   pwsh tools/test-install.ps1 -Kind msix
   ```

3. Run the Windows App Certification Kit on the `.msix` in `dist/store/`. It needs administrator rights.
4. Upload the `.msixupload` from `dist/store/`. Under device families, keep only Windows Desktop.
5. Copy the texts from [store/listing.md](store/listing.md), and use the images in `store/`.

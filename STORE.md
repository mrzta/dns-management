# Publishing to the Microsoft Store

1. In [Partner Center](https://partner.microsoft.com/dashboard), create an app and reserve its name. Avoid "Cloudflare" in the name, because it is their trademark.
2. Copy **Name**, **Publisher** and **PublisherDisplayName** from Product identity into `app/Package.appxmanifest`.
3. Set the version in the same file. The first number can't be 0 and the last must be 0, such as `1.0.1.0`.
4. Build the package. It ends up in `dist/store/` as an `.msixupload` file.

   ```powershell
   dotnet build app -c Release -p:ForStore=true -p:BaseIntermediateOutputPath=obj\store\ -p:BaseOutputPath=bin\store\
   ```

5. Upload it, and use the address of `PRIVACY.md` as the privacy policy.
6. Explain the `runFullTrust` capability: "Desktop app (WinUI 3) that calls a native library."
7. Start the description with "Requires a Cloudflare account." Don't use "Cloudflare" as a search term.
8. Tell the testers: "No account needed. Choose 'Try with sample data' on the first screen."

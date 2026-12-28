# Builds the Microsoft Store package.
#   pwsh tools/store.ps1
# Publisher details come from store/identity.json, which git ignores:
#   { "Name": "...", "Publisher": "CN=...", "PublisherDisplayName": "..." }
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$identity = Get-Content "$root\store\identity.json" -Raw | ConvertFrom-Json
$manifest = [xml](Get-Content "$root\app\Package.appxmanifest" -Raw)
$manifest.Package.Identity.Name = $identity.Name
$manifest.Package.Identity.Publisher = $identity.Publisher
$manifest.Package.Properties.PublisherDisplayName = $identity.PublisherDisplayName
$version = $manifest.Package.Identity.Version
if ($version -notmatch '^[1-9]\d*\.\d+\.\d+\.0$') { throw "Version $version won't be accepted: the first number can't be 0 and the last must be 0." }
$work = "$root\app\obj\store-manifest"; $null = New-Item -ItemType Directory -Force $work
$manifest.Save("$work\Package.appxmanifest")

$out = "$root\dist\store"
# A manifest left over from an earlier build can end up in the new package, so start clean.
foreach ($old in "$root\app\obj\store", "$root\app\bin\store", $out) { if (Test-Path $old) { Remove-Item $old -Recurse -Force } }
dotnet build "$root\app" -c Release -p:ForStore=true "-p:StoreManifest=$work\Package.appxmanifest" "-p:AppxPackageName=OpsDeskDns_${version}_x64" '-p:BaseIntermediateOutputPath=obj\store\' '-p:BaseOutputPath=bin\store\' -v quiet -nologo
if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }

# Look inside the package, not just at the build result.
$msix = Get-ChildItem $out -Recurse -Filter "*_${version}_x64.msix" | Select-Object -First 1
$upload = Get-ChildItem $out -Filter "*_${version}_x64.msixupload" | Select-Object -First 1
if (-not $msix -or -not $upload) { throw 'The package was not created.' }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($msix.FullName)
try {
  $names = $zip.Entries.FullName
  foreach ($need in 'OpsDeskDns.exe', 'dnscore.dll', 'opsdesk-dns-mcp.exe', 'resources.pri', 'THIRD-PARTY-NOTICES.txt') { if ($need -notin $names) { throw "Missing from the package: $need" } }
  $reader = [System.IO.StreamReader]::new($zip.GetEntry('AppxManifest.xml').Open()); $inside = [xml]$reader.ReadToEnd(); $reader.Close()
} finally { $zip.Dispose() }
if ($inside.Package.Identity.Name -ne $identity.Name -or $inside.Package.Identity.Publisher -ne $identity.Publisher) { throw 'The package has the wrong publisher details.' }
"Upload this: $($upload.FullName) ($([math]::Round($upload.Length / 1MB)) MB)"
"Identity: $($inside.Package.Identity.Name) $version"

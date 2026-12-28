# Builds the download for a GitHub release and checks it. Doesn't publish anything.
#   pwsh tools/release.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = ([xml](Get-Content "$root\app\DnsManagement.csproj")).Project.PropertyGroup.Version | Where-Object { $_ }
$folder = "$root\dist\DnsManagement"
$zip = "$root\dist\DnsManagement-$version-x64.zip"
function Assert-Ok([string]$What) { if ($LASTEXITCODE -ne 0) { throw "$What failed." } }

if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
dotnet publish "$root\app" -c Release -o $folder -v quiet -nologo; Assert-Ok 'Build'
Copy-Item "$root\core\target\release\dns-management-mcp.exe", "$root\README.md", "$root\PRIVACY.md", "$root\THIRD-PARTY-NOTICES.txt" $folder

# The key, private words and this PC's folder names must not be in any file, even inside .exe and .dll files.
# Runs through git so it uses the shell that comes with it.
git -C $root -c "alias.scan=!sh .githooks/scan.sh dir dist/DnsManagement" scan; Assert-Ok 'Private data scan'
& "$root\app\test-ui.ps1" -Exe "$folder\DnsManagement.exe"; Assert-Ok 'App test'

if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive "$folder\*" $zip -CompressionLevel Optimal
"$((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower())  $(Split-Path $zip -Leaf)" | Set-Content "$zip.sha256"
"Ready: $zip ($([math]::Round((Get-Item $zip).Length / 1MB)) MB)"

# Builds the EXE installer and zip for a GitHub release and checks them. Doesn't publish anything.
#   pwsh tools/release.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = ([xml](Get-Content "$root\app\DnsManagement.csproj")).Project.PropertyGroup.Version | Where-Object { $_ }
$folder = "$root\dist\OpsDeskDns"
$zip = "$root\dist\OpsDeskDns-x64-v$version.zip"
function Assert-Ok([string]$What) { if ($LASTEXITCODE -ne 0) { throw "$What failed." } }

if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
dotnet publish "$root\app" -c Release -o $folder -v quiet -nologo; Assert-Ok 'Build'
Copy-Item "$root\core\target\release\opsdesk-dns-mcp.exe", "$root\README.md", "$root\PRIVACY.md", "$root\THIRD-PARTY-NOTICES.txt" $folder

# New PCs don't have the C++ runtime, so our files must not need it.
foreach ($file in 'dnscore.dll', 'opsdesk-dns-mcp.exe') {
  if ([System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes("$folder\$file")) -match 'VCRUNTIME\d+\.dll') { throw "$file needs the C++ runtime, which new PCs don't have." }
}

# The key, private words and this PC's folder names must not be in any file, even inside .exe and .dll files.
# Runs through git so it uses the shell that comes with it.
git -C $root -c "alias.scan=!sh .githooks/scan.sh dir dist/OpsDeskDns" scan; Assert-Ok 'Private data scan'
& "$root\app\test-ui.ps1" -Exe "$folder\OpsDeskDns.exe"; Assert-Ok 'App test'

& "$root\app\test-mcp.ps1" -Exe "$folder\opsdesk-dns-mcp.exe"; Assert-Ok 'Approval window test'

if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive "$folder\*" $zip -CompressionLevel Optimal
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Qp "/DAppVersion=$version" "$root\installer\OpsDeskDns.iss"; Assert-Ok 'Installer'
foreach ($file in $zip, "$root\dist\OpsDeskDns-Setup-x64-v$version.exe") {
  "$((Get-FileHash $file -Algorithm SHA256).Hash.ToLower())  $(Split-Path $file -Leaf)" | Set-Content "$file.sha256"
  "Ready: $file ($([math]::Round((Get-Item $file).Length / 1MB)) MB)"
}

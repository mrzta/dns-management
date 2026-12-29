# Builds the EXE installer and zip for a GitHub release and checks them. Doesn't publish anything.
#   pwsh tools/release.ps1
param([string]$Version) # defaults to the one in the project file
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Version) { $Version = ([xml](Get-Content "$root\app\DnsManagement.csproj")).SelectNodes('//Version').InnerText | Where-Object { $_ -match '^\d' } }
$folder = "$root\dist\OpsDeskNs"
$zip = "$root\dist\OpsDeskNs-x64.zip"
function Assert-Ok([string]$What) { if ($LASTEXITCODE -ne 0) { throw "$What failed." } }

if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
dotnet publish "$root\app" -c Release -o $folder "-p:Version=$Version" -v quiet -nologo; Assert-Ok 'Build'
Copy-Item "$root\core\target\release\opsdesk-ns-mcp.exe", "$root\README.md", "$root\PRIVACY.md", "$root\THIRD-PARTY-NOTICES.txt" $folder

# New PCs don't have the C++ runtime, so our files must not need it.
foreach ($file in 'dnscore.dll', 'opsdesk-ns-mcp.exe') {
  if ([System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes("$folder\$file")) -match 'VCRUNTIME\d+\.dll') { throw "$file needs the C++ runtime, which new PCs don't have." }
}

# The copy used to test updating accepts updates from this PC, so it must never ship.
$bytes = [System.IO.File]::ReadAllBytes("$folder\OpsDeskNs.dll") # text can start at an odd or even byte
foreach ($start in 0, 1) { if ([System.Text.Encoding]::Unicode.GetString($bytes, $start, $bytes.Length - $start).Contains('OPSDESK_NS_TEST_FEED')) { throw 'This is the update test copy.' } }

# The key, private words and this PC's folder names must not be in any file, even inside .exe and .dll files.
# Runs through git so it uses the shell that comes with it.
git -C $root -c "alias.scan=!sh .githooks/scan.sh dir dist/OpsDeskNs" scan; Assert-Ok 'Private data scan'
& "$root\app\test-ui.ps1" -Exe "$folder\OpsDeskNs.exe"; Assert-Ok 'App test'

& "$root\app\test-mcp.ps1" -Exe "$folder\opsdesk-ns-mcp.exe"; Assert-Ok 'Approval window test'

if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive "$folder\*" $zip -CompressionLevel Optimal
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Qp "/DAppVersion=$version" "$root\installer\OpsDeskNs.iss"; Assert-Ok 'Installer'
foreach ($file in $zip, "$root\dist\OpsDeskNs-Setup-x64.exe") {
  "$((Get-FileHash $file -Algorithm SHA256).Hash.ToLower())  $(Split-Path $file -Leaf)" | Set-Content "$file.sha256"
  "Ready: $file ($([math]::Round((Get-Item $file).Length / 1MB)) MB)"
}

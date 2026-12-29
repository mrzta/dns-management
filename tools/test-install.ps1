# Installs each package the way a user would, runs the app and the MCP server, and uninstalls again.
#   pwsh tools/test-install.ps1 -Kind exe | msix      (msix needs Windows Developer Mode)
param([Parameter(Mandatory)][ValidateSet('exe', 'msix')][string]$Kind, [string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Version) { $Version = ([xml](Get-Content "$root\app\DnsManagement.csproj")).SelectNodes('//Version').InnerText | Where-Object { $_ -match '^\d' } }
function Assert($Condition, [string]$What) { if (-not $Condition) { throw "FAIL  $What" }; "ok    $What" }

if ($Kind -eq 'exe') {
  # A separate copy with its own name, folder and ID, so a real installation is never touched.
  $title = 'OpsDesk NS Test'
  $folder = "$env:LOCALAPPDATA\Programs\$title"
  $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{7E1D3B52-0C9A-4F6E-8B1D-2A5C9E4F7063}_is1'
  $shortcut = "$([Environment]::GetFolderPath('Programs'))\$title.lnk"
  $real = "$env:LOCALAPPDATA\Programs\OpsDesk NS"
  function Get-RealState { if (Test-Path $real) { (Get-ChildItem $real -Recurse -File | Sort-Object FullName | ForEach-Object { "$($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }) -join "`n" } else { 'not installed' } }
  $before = Get-RealState
  & "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" /Qp /DTestBuild "/DAppVersion=$version" "/DOutputDir=$root\dist\test" "$root\installer\OpsDeskNs.iss" | Out-Null
  Assert ($LASTEXITCODE -eq 0) 'the test installer builds'
  $quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER'
  $setup = Start-Process "$root\dist\test\OpsDeskNs-Setup-x64.exe" $quiet -Wait -PassThru
  Assert ($setup.ExitCode -eq 0) 'installs silently without administrator rights'
  try {
    $entry = Get-ItemProperty $key
    Assert ($entry.DisplayName -eq "$title $version" -and $entry.Publisher -eq 'OpsDesk' -and $entry.InstallLocation -eq "$folder\") "listed in Installed apps as '$($entry.DisplayName)' by $($entry.Publisher)"
    Assert (Test-Path $shortcut) 'has a Start menu shortcut'
    $again = Start-Process "$root\dist\test\OpsDeskNs-Setup-x64.exe" $quiet -Wait -PassThru
    Assert ($again.ExitCode -eq 0) 'installs over an existing copy'
    & "$root\app\test-ui.ps1" -Exe "$folder\OpsDeskNs.exe" | Select-Object -Last 2; Assert ($LASTEXITCODE -eq 0) 'the installed app works'
    & "$root\app\test-mcp.ps1" -Exe "$folder\opsdesk-ns-mcp.exe" | Select-Object -Last 1; Assert ($LASTEXITCODE -eq 0) 'the installed MCP server works'
  } finally { if (Test-Path "$folder\unins000.exe") { Start-Process "$folder\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait } }
  for ($i = 0; $i -lt 40 -and (Test-Path $folder); $i++) { Start-Sleep -Milliseconds 250 }
  Assert (-not (Test-Path $folder) -and -not (Test-Path $key) -and -not (Test-Path $shortcut)) 'uninstalls completely'
  Assert ((Get-RealState) -eq $before) "the real OpsDesk NS wasn't touched ($(if ($before -eq 'not installed') { $before } else { "$(($before -split "`n").Count) files" }))"
} else {
  $name = (Get-Content "$root\store\identity.json" -Raw | ConvertFrom-Json).Name
  if (Get-AppxPackage $name) { throw "$name is already installed. Uninstall it first." }
  $msix = Get-ChildItem "$root\dist\store" -Recurse -Filter "*_$version.0_x64.msix" | Select-Object -First 1
  $folder = "$root\dist\msix-test"
  $makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" | Select-Object -Last 1
  $null = & $makeappx unpack /p $msix.FullName /d $folder /o; Assert ($LASTEXITCODE -eq 0) 'the package opens'
  # The Store signs the package. Until then, Developer Mode can run the same files unsigned.
  Add-AppxPackage -Register "$folder\AppxManifest.xml"
  try {
    $package = Get-AppxPackage $name; Assert $package "installs as $($package.PackageFamilyName) $($package.Version)"
    Assert (Get-StartApps | Where-Object Name -eq 'OpsDesk NS') 'is in the Start menu as OpsDesk NS'
    & "$root\app\test-ui.ps1" -Package $name | Select-Object -Last 2; Assert ($LASTEXITCODE -eq 0) 'the packaged app works'
    & "$root\app\test-mcp.ps1" -Exe "$env:LOCALAPPDATA\Microsoft\WindowsApps\opsdesk-ns-mcp.exe" | Select-Object -Last 1; Assert ($LASTEXITCODE -eq 0) 'the MCP server starts by name'
  } finally { Get-AppxPackage $name | Remove-AppxPackage }
  Assert (-not (Get-AppxPackage $name)) 'uninstalls completely'
}

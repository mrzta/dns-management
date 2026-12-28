# Installs each package the way a user would, runs the app and the MCP server, and uninstalls again.
#   pwsh tools/test-install.ps1 -Kind exe | msix      (msix needs Windows Developer Mode)
param([Parameter(Mandatory)][ValidateSet('exe', 'msix')][string]$Kind)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = ([xml](Get-Content "$root\app\DnsManagement.csproj")).Project.PropertyGroup.Version | Where-Object { $_ }
function Assert($Condition, [string]$What) { if (-not $Condition) { throw "FAIL  $What" }; "ok    $What" }

if ($Kind -eq 'exe') {
  $folder = "$env:LOCALAPPDATA\Programs\OpsDesk NS"
  if (Test-Path $folder) { throw "OpsDesk NS is already installed in $folder. Uninstall it first." }
  $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{C2A4F0B7-5D0E-4E0B-9C55-6B1F3E7A9D24}_is1'
  $setup = Start-Process "$root\dist\OpsDeskNs-Setup-x64-v$version.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER' -Wait -PassThru
  Assert ($setup.ExitCode -eq 0) 'installs silently without administrator rights'
  try {
    $entry = Get-ItemProperty $key
    Assert ($entry.DisplayName -eq "OpsDesk NS $version" -and $entry.Publisher -eq 'OpsDesk') "listed in Installed apps as '$($entry.DisplayName)' by $($entry.Publisher)"
    Assert (Test-Path "$([Environment]::GetFolderPath('Programs'))\OpsDesk NS.lnk") 'has a Start menu shortcut'
    & "$root\app\test-ui.ps1" -Exe "$folder\OpsDeskNs.exe" | Select-Object -Last 2; Assert ($LASTEXITCODE -eq 0) 'the installed app works'
    & "$root\app\test-mcp.ps1" -Exe "$folder\opsdesk-ns-mcp.exe" | Select-Object -Last 1; Assert ($LASTEXITCODE -eq 0) 'the installed MCP server works'
  } finally { Start-Process "$folder\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait }
  for ($i = 0; $i -lt 40 -and (Test-Path $folder); $i++) { Start-Sleep -Milliseconds 250 }
  Assert (-not (Test-Path $folder) -and -not (Test-Path $key)) 'uninstalls completely'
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

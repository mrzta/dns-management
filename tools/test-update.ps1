# Updates a real installed copy from a pretend GitHub on this PC, and checks a tampered download is refused.
#   pwsh tools/test-update.ps1        (run tools/release.ps1 first)
# Uses the separate "OpsDesk NS Test" copy, so a real installation is never touched.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$root = Split-Path $PSScriptRoot
$version = ([xml](Get-Content "$root\app\DnsManagement.csproj")).SelectNodes('//Version').InnerText | Where-Object { $_ -match '^\d' }
$work = "$root\dist\update-test"; $folder = "$env:LOCALAPPDATA\Programs\OpsDesk NS Test"; $real = "$env:LOCALAPPDATA\Programs\OpsDesk NS"
$setupName = 'OpsDeskNs-Setup-x64.exe'; $port = Get-Random -Minimum 20000 -Maximum 40000
function Assert($Condition, [string]$What) { if (-not $Condition) { throw "FAIL  $What" }; "ok    $What" }
function Wait-For([scriptblock]$Test, [string]$What, [int]$Seconds = 15) {
  $end = (Get-Date).AddSeconds($Seconds)
  do { try { $r = & $Test } catch { $r = $null }; if ($r) { return $r }; Start-Sleep -Milliseconds 100 } while ((Get-Date) -lt $end)
  throw "FAIL  timed out waiting for $What"
}
$A = [System.Windows.Automation.AutomationElement]
function Get-App { Get-Process OpsDeskNs -ErrorAction Ignore | Where-Object { $_.Path -like "$folder\*" } | Select-Object -First 1 }
function Get-Names($Process) { $A::FromHandle($Process.MainWindowHandle).FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } }
function Press($Process, $Property, [string]$Value) {
  $e = $A::FromHandle($Process.MainWindowHandle).FindFirst('Descendants', [System.Windows.Automation.PropertyCondition]::new($Property, $Value))
  $e.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Get-RealState { if (Test-Path $real) { (Get-ChildItem $real -Recurse -File | Sort-Object FullName | ForEach-Object { "$($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }) -join "`n" } else { 'not installed' } }
function Write-Feed([string]$Digest) {
  @{ tag_name = "v$version"; assets = @(@{ name = $setupName; browser_download_url = "http://127.0.0.1:$port/$setupName"; digest = "sha256:$Digest" }) } | ConvertTo-Json -Depth 5 | Set-Content "$work\feed\release.json"
}
function Start-Old { $p = Start-Process "$folder\OpsDeskNs.exe" '--ignore-saved-key' -PassThru; $null = $p.Handle; $null = Wait-For { $p.Refresh(); $p.MainWindowHandle -ne 0 -and (Get-Names $p) -contains "Update to $version" } "the update button to offer $version"; $p }

if (Test-Path $folder) { throw "A test copy is already in $folder." }
$before = Get-RealState
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
$null = New-Item -ItemType Directory "$work\feed"
dotnet publish "$root\app" -c Release -o "$work\old" -p:TestVersion=0.0.1 '-p:BaseIntermediateOutputPath=obj\update\' '-p:BaseOutputPath=bin\update\' -v quiet -nologo
Assert ($LASTEXITCODE -eq 0) 'an old version (0.0.1) builds'
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
& $iscc /Qp /DTestBuild /DAppVersion=0.0.1 "/DSourceDir=$work\old" "/DOutputDir=$work\setup" "$root\installer\OpsDeskNs.iss" | Out-Null
& $iscc /Qp /DTestBuild "/DAppVersion=$version" "/DOutputDir=$work\feed" "$root\installer\OpsDeskNs.iss" | Out-Null
Assert ((Test-Path "$work\setup\$setupName") -and (Test-Path "$work\feed\$setupName")) 'both installers build'

$env:OPSDESK_NS_TEST_FEED_PORT = $port
$native = Add-Type -PassThru -Name Quiet -Namespace UpdateTest -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);'
$null = $native::SetErrorMode(0x8003) # a crash fails the test instead of showing a pop-up
$server = Start-Process python "-I -m http.server $port --bind 127.0.0.1 --directory `"$work\feed`"" -WindowStyle Hidden -PassThru
try {
  $null = Start-Process "$work\setup\$setupName" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER' -Wait -PassThru

  Write-Feed ('0' * 64)
  $app = Start-Old; Assert $true "the first page offers version $version"
  Press $app $A::AutomationIdProperty 'UpdateButton'
  $null = Wait-For { (Get-Names $app) -like "*didn't match the fingerprint*" } 'the tampered download to be refused' 40
  Assert (-not $app.HasExited -and (Get-Item "$folder\OpsDeskNs.exe").VersionInfo.FileVersion -like '0.0.1*') 'a tampered download is refused and nothing changes'
  $app.Kill(); $app.WaitForExit()

  Write-Feed (Get-FileHash "$work\feed\$setupName" -Algorithm SHA256).Hash.ToLower()
  $app = Start-Old
  Press $app $A::NameProperty 'Update now'
  $null = Wait-For { $app.HasExited } 'the old version to close' 60
  Assert ($app.ExitCode -eq 0) "the old version closed cleanly (code $($app.ExitCode))"
  $null = Wait-For { (Get-Item "$folder\OpsDeskNs.exe").VersionInfo.FileVersion -like "$version*" } 'the new version to be installed' 90
  $new = Wait-For { $p = Get-App; if ($p) { $p.Refresh(); if ($p.MainWindowHandle -ne 0 -and ((Get-Names $p) -like "Version $version*")) { $p } } } 'the new version to open by itself' 60
  Assert ($new.Id -ne $app.Id) "one click updated it and opened version $version"
} finally {
  Remove-Item Env:OPSDESK_NS_TEST_FEED_PORT
  if (-not $server.HasExited) { $server.Kill() }
  $left = Get-App; if ($left) { $left.Kill(); $left.WaitForExit() }
  if (Test-Path "$folder\unins000.exe") { Start-Process "$folder\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait }
}
$null = Wait-For { -not (Test-Path $folder) } 'the test copy to be removed'
Assert ((Get-RealState) -eq $before) "the real OpsDesk NS wasn't touched"

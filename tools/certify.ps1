# Runs Microsoft's Windows App Certification Kit on the Store package.
#   pwsh tools/certify.ps1
# Windows asks for administrator permission once, for Microsoft's tool only.
# Leave the PC alone while it runs: it opens and closes the app several times.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = ([xml](Get-Content "$root\app\DnsManagement.csproj")).SelectNodes('//Version').InnerText | Where-Object { $_ -match '^\d' }
$name = (Get-Content "$root\store\identity.json" -Raw | ConvertFrom-Json).Name
$msix = Get-ChildItem "$root\dist\store" -Recurse -Filter "*_$version.0_x64.msix" | Select-Object -First 1
if (-not $msix) { throw "Build the $version Store package first: pwsh tools/store.ps1" }
if (Get-AppxPackage $name) { throw "$name is already installed. Uninstall it first, so this can't affect it." }

$folder = "$root\dist\certify"; $report = "$folder\report.xml"; $log = "$folder\log.txt"
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
$null = New-Item -ItemType Directory $folder
Copy-Item $msix.FullName "$folder\package.msix"

try {
  "Checking $($msix.Name)"
  'Approve the Windows permission prompt. This then takes several minutes.'
  $tool = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"
  $line = "/c `"`"$tool`" reset > `"$log`" 2>&1 & `"$tool`" test -appxpackagepath `"$folder\package.msix`" -reportoutputpath `"$report`" >> `"$log`" 2>&1`""
  Start-Process "$env:SystemRoot\System32\cmd.exe" $line -Verb RunAs -WindowStyle Hidden -Wait
} finally {
  Get-AppxPackage $name | Remove-AppxPackage # in case the tool left it installed
}

if (-not (Test-Path $report)) { "No report was written. The tool said:"; Get-Content $log -Tail 15 -ErrorAction Ignore; 'CERTIFY done'; exit 1 }
$xml = [xml](Get-Content $report -Raw)
if ($xml.OuterXml -match 'manifest file for this app package could not be found') { "NOT A VALID RUN: the tool couldn't read the package, so ignore the results below." }
"Overall result: $($xml.REPORT.OVERALL_RESULT)"
foreach ($test in $xml.SelectNodes('//TEST')) {
  $result = $test.SelectSingleNode('RESULT').InnerText.Trim()
  if ($result -eq 'PASS') { continue }
  "$result$(if ($test.OPTIONAL -eq 'TRUE') { ' (optional)' }): $($test.NAME)"
  $test.SelectNodes('MESSAGES/MESSAGE') | Select-Object -First 8 | ForEach-Object { "    $($_.TEXT)" }
}
"$($xml.SelectNodes('//TEST[normalize-space(RESULT)="PASS"]').Count) of $($xml.SelectNodes('//TEST').Count) tests passed. Full report: $report"
'CERTIFY done'

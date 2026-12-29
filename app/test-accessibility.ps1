# Uses the app the way people with a screen reader or only a keyboard do, and runs Microsoft's accessibility rules on every page.
#   pwsh app/test-accessibility.ps1 [-Exe path] [-Shots folder]
# On GitHub it also takes pictures with high contrast and large text. Those are Windows settings, so it never changes them anywhere else.
param([string]$Exe = "$PSScriptRoot\bin\x64\Release\net11.0-windows10.0.26100.0\win-x64\OpsDeskNs.exe", [string]$Shots)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\test-helpers.ps1"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies UIAutomationClient, UIAutomationTypes, System.Collections.Concurrent, System.Runtime -TypeDefinition @'
using System; using System.Collections.Concurrent; using System.Runtime.InteropServices; using System.Windows.Automation;
public static class Reader {
  public static readonly ConcurrentQueue<string> Heard = new();
  /// Collects what a screen reader would be told to say.
  public static void Listen(AutomationElement window) {
    Automation.AddAutomationEventHandler(AutomationElement.NotificationEvent, window, TreeScope.Subtree, (s, e) => { if (e is NotificationEventArgs n) Heard.Enqueue(n.DisplayString); });
    Automation.AddAutomationEventHandler(AutomationElementIdentifiers.LiveRegionChangedEvent, window, TreeScope.Subtree, (s, e) => { try { Heard.Enqueue(((AutomationElement)s).Current.Name); } catch (Exception) { } });
  }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Box box);
  [StructLayout(LayoutKind.Sequential)] public struct Box { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct HighContrast { public int Size; public int Flags; [MarshalAs(UnmanagedType.LPWStr)] public string Scheme; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool SystemParametersInfoW(uint action, int size, ref HighContrast value, uint save);
  public static bool Contrast(bool on) { var value = new HighContrast { Size = Marshal.SizeOf<HighContrast>(), Flags = on ? 1 : 0, Scheme = "High Contrast Black" }; return SystemParametersInfoW(0x43, value.Size, ref value, 2); }
}
'@
$scanner = "$PSScriptRoot\..\tools\a11y\bin\Release\net11.0-windows\a11y.exe"
$script:problems = [System.Collections.Generic.List[string]]::new()
$script:known = [System.Collections.Generic.HashSet[string]]::new()

# Notes a failure and carries on, so one run shows everything that is wrong.
function Step([string]$Name, [scriptblock]$Do) {
  $script:step = $Name
  try { & $Do; "ok    $Name" }
  catch {
    $script:problems.Add("$_"); "FAIL  $_"
    if ($process.HasExited) { throw "The app closed with code $($process.ExitCode)" }
    Save-Shot ('failed-' + ($Name -replace '\W+', '-'))
    if (Find-By $A::AutomationIdProperty 'PrimaryButton') { Send-Key '{ESC}'; Start-Sleep -Milliseconds 600 }
  }
}
function Start-App {
  $script:process = Start-Process $Exe '--ignore-saved-key' -PassThru
  $script:window = Wait-Until { $process.Refresh(); if ($process.MainWindowHandle -ne 0) { $A::FromHandle($process.MainWindowHandle) } } 'the window' 20
}
function Check([string]$Page) {
  Start-Sleep -Milliseconds 700 # animations hide controls while they run
  $lines = & $scanner $process.Id 2>$null
  if ($LASTEXITCODE -ne 0) { $script:problems.Add("${Page}: the scan didn't finish"); return }
  $bad = @($lines | Where-Object { $_ -like 'PROBLEM *' })
  $bad | Select-Object -Unique | ForEach-Object { $script:problems.Add("${Page}: $_") }
  $lines | Where-Object { $_ -like 'KNOWN *' } | ForEach-Object { $null = $script:known.Add($_) }
  "ok    scanned: $Page ($($bad.Count) problems)"
}
function Save-Shot([string]$Name) {
  if (-not $Shots) { return }
  Start-Sleep -Milliseconds 900
  $box = [Reader+Box]::new(); $null = [Reader]::GetWindowRect($process.MainWindowHandle, [ref]$box)
  $image = [System.Drawing.Bitmap]::new($box.Right - $box.Left, $box.Bottom - $box.Top); $g = [System.Drawing.Graphics]::FromImage($image); $dc = $g.GetHdc()
  $null = [Reader]::PrintWindow($process.MainWindowHandle, $dc, 2); $g.ReleaseHdc($dc)
  $null = New-Item -ItemType Directory -Force $Shots; $image.Save("$((Resolve-Path $Shots).Path)\$Name.png"); $g.Dispose(); $image.Dispose()
}
function Send-Key([string]$Keys) { $null = [Reader]::SetForegroundWindow($process.MainWindowHandle); [System.Windows.Forms.SendKeys]::SendWait($Keys); Start-Sleep -Milliseconds 120 }
function Get-Focus { $f = $A::FocusedElement; if ($f.Current.ProcessId -ne $process.Id) { throw "[$script:step] the keyboard focus left the app: $($f.Current.Name)" }; $f }
function Show-Focus($f) { "$($f.Current.Name)#$($f.Current.AutomationId)" }
# Tabs through everything until it comes round again, and returns what was reached.
function Get-TabStops([int]$Most = 90) {
  $seen = [System.Collections.Generic.List[string]]::new(); $first = $null
  for ($i = 0; $i -lt $Most; $i++) {
    Send-Key '{TAB}'; $f = Get-Focus; $id = Show-Focus $f
    if (-not $f.Current.Name) { $script:problems.Add("$($script:step): something without a name gets the focus ($($f.Current.ClassName) $($f.Current.AutomationId))") }
    $key = ($f.GetRuntimeId() -join '.')
    if ($key -eq $first) { return $seen }
    if (-not $first) { $first = $key }
    $seen.Add($id)
  }
  throw "[$script:step] Tab never came back to the start. Reached: $($seen -join ', ')"
}
function Tab-To([string]$Pattern, [int]$Most = 90) {
  for ($i = 0; $i -lt $Most; $i++) { if ((Show-Focus (Get-Focus)) -like $Pattern) { return }; Send-Key '{TAB}' }
  throw "[$script:step] Tab never reached '$Pattern'. Focus is on $(Show-Focus (Get-Focus))"
}
function Assert-Reached($Stops, [string[]]$Wanted) { foreach ($w in $Wanted) { if (-not ($Stops -like $w)) { throw "[$script:step] Tab never reached '$w'. Reached: $($Stops -join ', ')" } } }
function Wait-Heard([string]$Pattern) { $null = Wait-Until { [Reader]::Heard.ToArray() -like $Pattern } "the announcement '$Pattern' (heard: $([Reader]::Heard.ToArray() -join ' | '))" }

$failed = $false
Start-App
try {
  [Reader]::Listen($window)

  # ---- Only a keyboard, with everything announced ------------------------------------
  Step 'keyboard: the first page' { Assert-Reached (Get-TabStops) '*#KeyBox', 'Just looking*', '*#UpdateButton' }
  Step 'announced: a mistyped key' { Tab-To '*#KeyBox'; Send-Key 'oops{ENTER}'; Wait-Heard "*doesn't look like a Cloudflare key*" }
  Check 'first page with a message'; Save-Shot 'start'
  Step 'keyboard: open the sample account' { Tab-To 'Just looking*'; Send-Key '{ENTER}'; Wait-Text 'Active, 6 records' }
  Step 'keyboard: everything on the records page' { Assert-Reached (Get-TabStops) '*#AddButton', '*#FilterBox', '*#TypeBox', '*#SelectButton', '*#EmailButton', 'Refresh#*', 'Export records#*', 'A record, *' }
  Step 'keyboard: Escape closes a dialog, and focus goes back' {
    Tab-To '*#AddButton'; Send-Key '{ENTER}'; $null = Get-Id 'ValueBox'; Start-Sleep -Milliseconds 400
    $stops = Get-TabStops; Assert-Reached $stops '*#ValueBox', '*#PrimaryButton'; if ($stops -like '*#FilterBox') { throw 'Tab left the dialog' }
    Send-Key '{ESC}'; Wait-Until { (Show-Focus (Get-Focus)) -like '*#AddButton' } 'focus back on Add record' | Out-Null
  }
  Step 'keyboard and announced: delete a record, and stay in the list' {
    Tab-To '*#FilterBox'; Send-Key 'ftp'; Wait-Gone 'CAA record*'; Tab-To 'Delete A ftp.example.com#*'; Send-Key '{ENTER}'; $null = Wait-Dialog
    if ((Show-Focus (Get-Focus)) -notlike 'Cancel#*') { throw "Cancel should be ready first, but focus is on $(Show-Focus (Get-Focus))" }
    Tab-To '*#PrimaryButton'; Send-Key '{ENTER}'; Wait-Heard '*Deleted A ftp.example.com.*'
    Tab-To '*#UndoButton'; Send-Key '{ENTER}'; Wait-Heard '*Undone.*'; $null = Get-Row 'A record, ftp.example.com*'
  }
  Step 'keyboard: after saving a record, focus is still on it' {
    Set-Text 'FilterBox' 'ftp'; Wait-Gone 'CAA record*'
    Tab-To 'Edit A ftp.example.com#*'; Send-Key '{ENTER}'; Set-Text 'ValueBox' '192.0.2.99'; Confirm-Dialog; Wait-Heard '*Record saved.*'
    Wait-Until { (Show-Focus (Get-Focus)) -like '*A*ftp.example.com*' } 'focus on the saved record' | Out-Null
    Set-Text 'FilterBox' ''; Wait-Text 'CAA record*'
  }
  Step 'announced: how many records are selected' { Press (Get-Id 'SelectButton'); Add-Selection 'A record, ftp.example.com*'; Wait-Heard '1 selected' }

  # ---- Microsoft's rules on every page ------------------------------------------------
  Step 'scan: records' { Check 'several records'; Save-Shot 'select'; Press (Get-Id 'SelectButton'); Check 'records' }
  Step 'scan: add a record' { Press (Get-Id 'AddButton'); $null = Wait-Dialog; Check 'add a record'; Save-Shot 'add'; Stop-Dialog }
  Step 'scan: set up email' {
    Press (Get-Id 'EmailButton'); $null = Wait-Dialog; Check 'set up email'; Save-Shot 'email'; Confirm-Dialog
    Wait-Text 'Set up Google Workspace on*'; $null = Wait-Dialog; Check 'review changes'; Save-Shot 'review'; Stop-Dialog
  }
  Step 'scan: health' { Select-Item (Get-Id 'HealthTab'); Check 'health'; Save-Shot 'health' }
  Step 'scan: features' { Select-Item (Get-Id 'FeaturesTab'); Wait-Text 'Needs the*'; Check 'features' }
  Step 'scan: restore' { Select-Item (Get-Id 'RestoreTab'); Wait-Text '*6 records*'; Check 'restore' }
  Step 'scan: changes made elsewhere' { Select-Item (Get-Named 'example.org'); Wait-Text '*changed outside this app since*'; Check 'changes made elsewhere'; Save-Shot 'outside' }
  Step 'scan: overview' { Select-Item (Get-Id 'OverviewItem'); Wait-Text '*to look at'; Check 'overview'; Save-Shot 'overview' }
  Step 'scan: history' { Select-Item (Get-Id 'HistoryItem'); Wait-Text 'Changed A ftp*'; Check 'history'; Save-Shot 'history' }
  Step 'scan: all features' { Select-Item (Get-Id 'ExploreItem'); $null = Get-Row '*, For a domain, * action*'; Check 'all features' }
  Step 'scan: accounts' { Select-Item (Get-Id 'AccountItem'); $null = Get-Named 'Leave'; Check 'accounts' }

  # ---- High contrast and large text ----------------------------------------------------
  if ($Shots -and $env:GITHUB_ACTIONS) {
    function Save-Tour([string]$Prefix) {
      $script:step = $Prefix; Start-App
      Save-Shot "$Prefix-start"; Press (Get-Like 'Just looking*'); Wait-Text 'Active, 6 records'; Press (Get-Id 'SelectButton'); Save-Shot "$Prefix-records"
      Press (Get-Id 'AddButton'); $null = Wait-Dialog; Save-Shot "$Prefix-add"; Stop-Dialog
      Select-Item (Get-Id 'HealthTab'); Save-Shot "$Prefix-health"; Select-Item (Get-Id 'OverviewItem'); Wait-Text '*to look at'; Save-Shot "$Prefix-overview"
      $process.Kill(); $process.WaitForExit()
    }
    $process.Kill(); $process.WaitForExit()
    "high contrast on: $([Reader]::Contrast($true))"; Start-Sleep 3; Save-Tour 'contrast'; $null = [Reader]::Contrast($false); Start-Sleep 3
    $null = New-Item 'HKCU:\Software\Microsoft\Accessibility' -Force; Set-ItemProperty 'HKCU:\Software\Microsoft\Accessibility' TextScaleFactor 200 -Type DWord; Save-Tour 'largetext'
  }
} catch {
  "FAIL  $($_.Exception.Message)"; $failed = $true
  if (-not $process.HasExited) { try { Save-Shot 'failed' } catch { }; 'On screen: ' + (($script:window.FindAll($Tree, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique -First 70) -join ' | ') }
} finally {
  if (-not $process.HasExited) { $process.Kill() }
}
if ($known.Count) { "`nFaults in Windows' own controls, reported to Microsoft:"; $known | ForEach-Object { "  $_" } }
if ($problems.Count) { "`nProblems:"; $problems | ForEach-Object { "  $_" }; $failed = $true }
if ($failed) { exit 1 }
'All accessibility checks passed.'
exit 0

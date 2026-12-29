# Hammers the app with fast random actions on its sample account, looking for crashes and unexpected errors.
#   pwsh app/test-stress.ps1 [-Seconds 45] [-Seed 1]
# -Stale also presses things that have already disappeared. People can't do that, and it can upset Windows itself.
param([string]$Exe = "$PSScriptRoot\bin\x64\Release\net11.0-windows10.0.26100.0\win-x64\OpsDeskNs.exe", [int]$Seconds = 45, [int]$Seed = 1, [switch]$Stale)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$Win = Add-Type -PassThru -Name "Win$Seed" -Namespace Stress -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
[DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);
[DllImport("user32.dll")] public static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
'@
$A = [System.Windows.Automation.AutomationElement]; $all = [System.Windows.Automation.Condition]::TrueCondition
$random = [System.Random]::new($Seed)
$fast = [System.Windows.Automation.CacheRequest]::new(); foreach ($x in $A::NameProperty, $A::IsEnabledProperty, $A::IsControlElementProperty) { $fast.Add($x) }
# Never leaves the app: no web pages, file pickers or other programs.
$skip = '^(Minimize|Maximize|Restore|Close|Export records|Open|Create a key on Cloudflare|Edit my key on Cloudflare|Get it from GitHub|Update.*|Version.*)$'
$texts = 'www', '@', '', '192.0.2.1', 'not-an-ip', 'a b', 'x', 'dns', 'page rule', '{', '{"a":1}', '99999', '-1', ('long' * 80), "O'Neil <b>", 'é漢字'
# If it crashes: no Windows pop-up, and .NET writes down what was running and a small memory dump.
$null = $Win::SetErrorMode(0x8003)
$crash = Join-Path ([System.IO.Path]::GetTempPath()) "OpsDeskNs-stress-$Seed"; $null = New-Item -ItemType Directory -Force $crash
$info = [System.Diagnostics.ProcessStartInfo]::new((Resolve-Path $Exe).Path, '--ignore-saved-key'); $info.UseShellExecute = $false; $info.RedirectStandardError = $true
$info.Environment['DOTNET_DbgEnableMiniDump'] = '1'; $info.Environment['DOTNET_DbgMiniDumpType'] = '1'; $info.Environment['DOTNET_DbgMiniDumpName'] = "$crash\crash.dmp"
$p = [System.Diagnostics.Process]::Start($info); $errors = $p.StandardError.ReadToEndAsync()
$log = Join-Path ([System.IO.Path]::GetTempPath()) "OpsDeskNs-test-$($p.Id)\errors.log"
$done = 0; $missed = 0; $recent = [System.Collections.Generic.Queue[string]]::new(); $peak = 0
function Move-Away([int]$W, [int]$H) { $null = $Win::SetWindowPos($p.MainWindowHandle, 0, -4000, 100, $W, $H, 0x14) } # off-screen, without taking focus
function Act($Element, [string]$Name) {
  foreach ($pattern in $Element.GetSupportedPatterns()) {
    switch -Wildcard ($pattern.ProgrammaticName) {
      'InvokePattern*' { $Element.GetCurrentPattern($pattern).Invoke(); return "press $Name" }
      'TogglePattern*' { $Element.GetCurrentPattern($pattern).Toggle(); return "toggle $Name" }
      'SelectionItemPattern*' { $Element.GetCurrentPattern($pattern).Select(); return "select $Name" }
      'ExpandCollapsePattern*' { $e = $Element.GetCurrentPattern($pattern); if ($e.Current.ExpandCollapseState -eq 'Collapsed') { $e.Expand(); return "expand $Name" } else { $e.Collapse(); return "collapse $Name" } }
      'ValuePattern*' { $v = $Element.GetCurrentPattern($pattern); if (-not $v.Current.IsReadOnly) { $t = $texts[$random.Next($texts.Count)]; $v.SetValue($t); return "type '$($t.Substring(0, [Math]::Min(12, $t.Length)))' in $Name" } }
    }
  }
}
function Get-Problem {
  $p.Refresh()
  if ($p.HasExited) { return "the app closed with code 0x$('{0:X}' -f $p.ExitCode)" }
  $answer = [IntPtr]::Zero; $cpu = $p.TotalProcessorTime
  if ($Win::SendMessageTimeoutW($p.MainWindowHandle, 0, 0, 0, 0, 10000, [ref]$answer) -eq 0) { $p.Refresh(); return "the window froze for 10 seconds (it used $([math]::Round(($p.TotalProcessorTime - $cpu).TotalSeconds, 1)) s of processor time meanwhile)" }
  if (Test-Path $log) { return "unexpected error:`n$((Get-Content $log -TotalCount 14) -join "`n")" }
}
try {
  for ($i = 0; $i -lt 200 -and $p.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 50; $p.Refresh() }
  Move-Away 1300 850
  $end = (Get-Date).AddSeconds($Seconds); $problem = $null
  while ((Get-Date) -lt $end -and -not ($problem = Get-Problem)) {
    try {
      $active = $fast.Activate() # reads names and states in one go, which is much quicker
      try { $elements = @($A::FromHandle($p.MainWindowHandle).FindAll('Descendants', $all) | Where-Object { $_.Cached.IsEnabled -and $_.Cached.IsControlElement -and $_.Cached.Name -notmatch $skip }) } finally { $active.Dispose() }
    } catch { $missed++; continue }
    if (-not $elements.Count) { Start-Sleep -Milliseconds 30; continue }
    foreach ($n in 1..$(if ($Stale) { $random.Next(1, 6) } else { 1 })) {
      $e = $elements[$random.Next($elements.Count)]
      try { $what = Act $e $e.Cached.Name; if ($what) { $done++; $recent.Enqueue($what); if ($recent.Count -gt 12) { $null = $recent.Dequeue() } } } catch { $missed++ }
    }
    if ($random.Next(12) -eq 0) { Move-Away $random.Next(300, 1900) $random.Next(200, 1100); $recent.Enqueue('resize') }
    $peak = [Math]::Max($peak, $p.WorkingSet64)
  }
  if (-not $problem) { Start-Sleep -Seconds 1; $problem = Get-Problem }
  if ($problem) {
    "FAIL  seed $Seed after $done actions: $problem"; "last actions: $($recent -join ' > ')"
    if ($p.HasExited -and $errors.Wait(5000)) { "what was running:"; ($errors.Result -split "`n" | Select-Object -First 25) -join "`n"; if (Test-Path "$crash\crash.dmp") { "memory dump: $crash\crash.dmp" } }
    exit 1
  }
  "ok    seed ${Seed}: $done random actions, no crash or unexpected error, most memory $([math]::Round($peak / 1MB)) MB"
} finally { if (-not $p.HasExited) { $p.Kill() } }
exit 0

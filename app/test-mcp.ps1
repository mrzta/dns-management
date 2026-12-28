# Checks the MCP server's real approval window, using the pretend account.
#   pwsh app/test-mcp.ps1
param([string]$Exe = "$PSScriptRoot\..\core\target\release\opsdesk-dns-mcp.exe")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$info = [System.Diagnostics.ProcessStartInfo]::new((Resolve-Path $Exe).Path, '--sample')
$info.RedirectStandardInput = $info.RedirectStandardOutput = $true; $info.UseShellExecute = $false; $info.CreateNoWindow = $true
$p = [System.Diagnostics.Process]::Start($info)
$script:id = 0
function Send([string]$Tool, $Arguments) {
  $script:id++
  $p.StandardInput.WriteLine((@{ jsonrpc = '2.0'; id = $script:id; method = 'tools/call'; params = @{ name = $Tool; arguments = $Arguments } } | ConvertTo-Json -Compress -Depth 9)); $p.StandardInput.Flush()
}
function Receive { ($p.StandardOutput.ReadLine() | ConvertFrom-Json).result }
function Wait-Window {
  $condition = [System.Windows.Automation.PropertyCondition]::new($A::ProcessIdProperty, $p.Id)
  for ($i = 0; $i -lt 100; $i++) { $w = $A::RootElement.FindFirst('Children', $condition); if ($w) { return $w }; Start-Sleep -Milliseconds 50 }
  throw 'The approval window never appeared.'
}
function Get-Button($Window, [string]$Name) {
  for ($i = 0; $i -lt 40; $i++) { $b = $Window.FindFirst('Descendants', [System.Windows.Automation.PropertyCondition]::new($A::NameProperty, $Name)); if ($b) { return $b }; Start-Sleep -Milliseconds 50 }
  throw "No button called '$Name'."
}
# These are classic Windows buttons, so press them with a click message.
$User32 = Add-Type -PassThru -Name User32 -Namespace Test -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);'
function Press($Button) { $null = $User32::PostMessageW([IntPtr]$Button.Current.NativeWindowHandle, 0xF5, 0, 0) }
function Assert($Condition, [string]$What) { if (-not $Condition) { throw $What }; "ok    $What" }
$record = @{ domain = 'example.com'; type = 'A'; name = 'ai'; content = '192.0.2.200' }
function Test-Exists { Send 'get_domain' @{ domain = 'example.com' }; [bool](((Receive).content[0].text | ConvertFrom-Json).records | Where-Object name -eq 'ai.example.com') }
try {
  Send 'add_record' $record; $w = Wait-Window; $allow = Get-Button $w 'Allow this once'; $refuse = Get-Button $w "Don't allow"
  Assert (-not $allow.Current.IsEnabled) 'Allow is off when the window opens'
  Assert (-not $allow.Current.AccessKey -and -not $refuse.Current.AccessKey) 'no letter key can press a button'
  $all = ($w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }) -join ' '
  Assert ($all -like '*ADD this DNS record*ai.example.com*192.0.2.200*') 'the window shows the record'
  Press $allow; Start-Sleep -Milliseconds 200; Assert ($allow.Current.NativeWindowHandle -and -not $allow.Current.IsEnabled) 'clicking Allow too early does nothing'
  Press $refuse; Assert ((Receive).isError) "Don't allow refuses"
  Send 'add_record' $record; $w = Wait-Window; $w.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close()
  Assert ((Receive).isError) 'closing the window refuses'
  Assert (-not (Test-Exists)) 'nothing was added'
  Send 'add_record' $record; $w = Wait-Window; $allow = Get-Button $w 'Allow this once'
  for ($i = 0; $i -lt 80 -and -not $allow.Current.IsEnabled; $i++) { Start-Sleep -Milliseconds 50 }
  Press $allow; Assert (-not (Receive).isError) 'Allow works after two seconds'
  Assert (Test-Exists) 'the record was added'
  'All approval checks passed.'
} catch { "FAIL  $($_.Exception.Message)"; exit 1 } finally { if (-not $p.HasExited) { $p.Kill() } }
exit 0

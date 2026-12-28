# Takes the Store screenshots from the app's sample account.   pwsh tools/screenshots.ps1
param([string]$Exe = "$PSScriptRoot\..\dist\OpsDeskNs\OpsDeskNs.exe")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
$Win = Add-Type -PassThru -Name Win -Namespace Shots -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
'@
$A = [System.Windows.Automation.AutomationElement]; $All = [System.Windows.Automation.TreeScope]::Descendants
$out = "$PSScriptRoot\..\store\screenshots"; $null = New-Item -ItemType Directory -Force $out
$p = Start-Process $Exe '--ignore-saved-key' -PassThru
function Find($Property, $Value) {
  for ($i = 0; $i -lt 80; $i++) { $p.Refresh(); if ($p.MainWindowHandle -ne 0) { $e = $A::FromHandle($p.MainWindowHandle).FindFirst($All, [System.Windows.Automation.PropertyCondition]::new($Property, $Value)); if ($e) { return $e } }; Start-Sleep -Milliseconds 100 }
  throw "Not found: $Value"
}
function Press($e) { $e.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke() }
function Select-It([string]$Id) { (Find $A::AutomationIdProperty $Id).GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select() }
function Save-Shot([string]$Name) {
  Start-Sleep -Milliseconds 900
  $image = [System.Drawing.Bitmap]::new(1600, 1000); $g = [System.Drawing.Graphics]::FromImage($image); $dc = $g.GetHdc()
  $null = $Win::PrintWindow($p.MainWindowHandle, $dc, 2); $g.ReleaseHdc($dc)
  # Leave out the invisible border Windows adds around every window.
  $cut = $image.Clone([System.Drawing.Rectangle]::new(14, 2, 1572, 982), $image.PixelFormat)
  $cut.Save("$out\$Name.png", [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $image.Dispose(); $cut.Dispose(); "saved $Name.png"
}
try {
  $start = Find $A::NameProperty 'Just looking? Try with sample data'
  $null = $Win::SetWindowPos($p.MainWindowHandle, 0, 0, 0, 1600, 1000, 0x16) # size only, in the background
  Save-Shot '5-connect'
  Press $start; $null = Find $A::NameProperty 'Active, 6 records'; Save-Shot '1-records'
  Select-It 'HealthTab'; Save-Shot '2-health'
  Select-It 'FeaturesTab'; $null = Find $A::NameProperty 'Locked'; Save-Shot '3-features'
  Press (Find $A::AutomationIdProperty 'AddButton'); $null = Find $A::AutomationIdProperty 'ValueBox'; Save-Shot '4-add-record'
} finally { if (-not $p.HasExited) { $p.Kill() } }

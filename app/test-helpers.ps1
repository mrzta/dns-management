# Finds and uses controls the way assistive technology does. Shared by the app tests.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$Tree = [System.Windows.Automation.TreeScope]::Descendants
$script:step = 'start'

function Wait-Until([scriptblock]$Test, [string]$What, [int]$Seconds = 8) {
  $end = (Get-Date).AddSeconds($Seconds)
  do {
    try { $result = & $Test } catch { $result = $null }
    if ($result) { return $result }
    Start-Sleep -Milliseconds 60
  } while ((Get-Date) -lt $end)
  throw "[$script:step] timed out waiting for: $What"
}
function Find-By($Property, $Value, $Root = $script:window) {
  $Root.FindFirst($Tree, [System.Windows.Automation.PropertyCondition]::new($Property, $Value))
}
function Get-Id([string]$Id) { Wait-Until { Find-By $A::AutomationIdProperty $Id } "control '$Id'" }
function Get-Named([string]$Name) { Wait-Until { Find-By $A::NameProperty $Name } "'$Name'" }
function Get-Like([string]$Pattern) {
  $script:window.FindAll($Tree, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -like $Pattern } | Select-Object -First 1
}
function Wait-Text([string]$Pattern) { $null = Wait-Until { Get-Like $Pattern } "text '$Pattern'" }
function Wait-Gone([string]$Pattern) { $null = Wait-Until { -not (Get-Like $Pattern) } "'$Pattern' to disappear" }
function Use-Pattern($Element, $Pattern) { $Element.GetCurrentPattern($Pattern::Pattern) }
function Press($Element) {
  $null = Wait-Until { $Element.Current.IsEnabled } "'$($Element.Current.Name)' to be enabled"
  (Use-Pattern $Element ([System.Windows.Automation.InvokePattern])).Invoke()
}
function Select-Item($Element) { (Use-Pattern $Element ([System.Windows.Automation.SelectionItemPattern])).Select() }
function Set-Text([string]$Id, [string]$Value) { (Use-Pattern (Get-Id $Id) ([System.Windows.Automation.ValuePattern])).SetValue($Value) }
function Get-Row([string]$Pattern) { Wait-Until { Get-Like $Pattern } "row '$Pattern'" }
# Buttons in a row are named after it, such as "Delete A ftp.example.com".
function Press-InRow([string]$Row, [string]$Button) {
  Press (Wait-Until { (Get-Row $Row).FindAll($Tree, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -like "$Button *" } | Select-Object -First 1 } "'$Button' in '$Row'")
}
function Add-Selection([string]$Row) { (Use-Pattern (Get-Row $Row) ([System.Windows.Automation.SelectionItemPattern])).AddToSelection() }
# Dialogs ignore clicks while they are still sliding in.
function Wait-Dialog { $button = Get-Id 'PrimaryButton'; Start-Sleep -Milliseconds 350; $button }
function Confirm-Dialog { Press (Wait-Dialog) }
function Stop-Dialog { $null = Wait-Dialog; Press (Get-Named 'Cancel'); $null = Wait-Until { -not (Find-By $A::AutomationIdProperty 'PrimaryButton') } 'the dialog to close' }
# For a question that follows another one, which may still be closing.
function Confirm-Question([string]$Title) { Wait-Text $Title; Confirm-Dialog }
function Step([string]$Name, [scriptblock]$Do) { $script:step = $Name; & $Do; "ok    $Name" }

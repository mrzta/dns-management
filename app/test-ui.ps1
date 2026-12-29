# Clicks through the real app using its built-in sample account. Never touches Cloudflare or a saved key.
#   pwsh app/test-ui.ps1 [-Exe path]
#   pwsh app/test-ui.ps1 -Package Publisher.Name   (an installed Store package)
param([string]$Exe = "$PSScriptRoot\bin\x64\Release\net11.0-windows10.0.26100.0\win-x64\OpsDeskNs.exe", [string]$Package)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\test-helpers.ps1"

if ($Package) {
  $installed = Get-AppxPackage $Package
  # Starts an installed package with options, which the Start menu can't do.
  Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("2e941141-7f97-4756-ba1d-9decde894a3d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IActivator { void ActivateApplication([MarshalAs(UnmanagedType.LPWStr)] string app, [MarshalAs(UnmanagedType.LPWStr)] string args, int options, out uint pid); }
[ComImport, Guid("45BA127D-10A8-46EA-8AB7-56EA9078943C")] class Activator { }
public static class Package { public static uint Start(string app, string args) { uint pid; ((IActivator)new Activator()).ActivateApplication(app, args, 0, out pid); return pid; } }
'@
  $null = [Package]::Start("$($installed.PackageFamilyName)!App", '--ignore-saved-key')
  $process = Wait-Until { Get-Process OpsDeskNs -ErrorAction Ignore | Where-Object { $_.Path -like "$($installed.InstallLocation)\*" } | Select-Object -First 1 } 'the packaged app to start' 20
} else {
  $process = Start-Process $Exe '--ignore-saved-key' -PassThru
}
try {
  $script:window = Wait-Until { $process.Refresh(); if ($process.MainWindowHandle -ne 0) { $A::FromHandle($process.MainWindowHandle) } } 'the window' 20

  Step 'onboarding: Connect stays off until a key is typed' {
    if ((Get-Id 'ConnectButton').Current.IsEnabled) { throw 'Connect was enabled with no key' }
  }
  Step 'onboarding: a mistyped key is explained, not sent' {
    Set-Text 'KeyBox' 'oops'; Press (Get-Id 'ConnectButton'); Wait-Text "That doesn't look like a Cloudflare key*"
  }
  Step 'onboarding: a Global API Key asks for the email' {
    Set-Text 'KeyBox' ('0' * 37); $null = Get-Id 'EmailBox'; Press (Get-Id 'ConnectButton'); Wait-Text '*login email is needed too*'
  }
  Step 'version and update button are on the first page' { $null = Wait-Until { $n = (Find-By $A::AutomationIdProperty 'UpdateButton').Current.Name; $n -match '^(Version \d+\.\d+\.\d+|Update to \d)' } 'the update button' }
  Step 'sample account opens' { Press (Get-Like 'Just looking*'); Wait-Text 'Active, 6 records'; if ((Get-Named 'Sample data').Current.Name -ne 'Sample data') { throw 'Not the sample account' } }
  Step 'delete, then undo' {
    Press-InRow 'A record, ftp.example.com*' 'Delete'; Confirm-Dialog; Wait-Text 'Deleted A ftp.example.com.'; Wait-Gone 'A record, ftp.example.com*'
    Press (Get-Id 'UndoButton'); Wait-Text 'Undone.'; $null = Get-Row 'A record, ftp.example.com*'
  }
  Step 'cancel deletes nothing' {
    Press-InRow 'A record, ftp.example.com*' 'Delete'; $null = Wait-Dialog; Press (Get-Named 'Cancel'); Wait-Gone 'Delete this record?'; $null = Get-Row 'A record, ftp.example.com*'
  }
  Step 'a bad value is explained and keeps what was typed' {
    Press (Get-Id 'AddButton'); Set-Text 'NameBox' 'api'; Set-Text 'ValueBox' 'not-an-ip'; Confirm-Dialog; Wait-Text '*is not an IPv4 address*'
    Set-Text 'ValueBox' '192.0.2.77'; Confirm-Dialog; Wait-Text 'Record added.'; $null = Get-Row 'A record, api.example.com, 192.0.2.77*'
  }
  Step 'edit a record' {
    Press-InRow 'A record, api.example.com*' 'Edit'; Set-Text 'ValueBox' '192.0.2.78'; Confirm-Dialog; Wait-Text 'Record saved.'; $null = Get-Row 'A record, api.example.com, 192.0.2.78*'
  }
  Step 'edit a record made of several fields (CAA)' {
    Press-InRow 'CAA record*' 'Edit'; Set-Text 'Data_value' 'pki.goog'; Confirm-Dialog; Wait-Text 'Record saved.'
  }
  Step 'filter' { Set-Text 'FilterBox' 'www'; Wait-Gone 'A record, ftp.example.com*'; Set-Text 'FilterBox' ''; $null = Get-Row 'A record, ftp.example.com*' }
  Step 'health: apply a suggested fix' {
    Select-Item (Get-Id 'HealthTab'); Wait-Text 'No DMARC record'; Press (Get-Row 'Review fix: No DMARC record'); Confirm-Dialog; Wait-Text 'Record added.'; Wait-Gone 'No DMARC record'
  }
  Step 'health: turn DNSSEC on' { Press (Get-Named 'Turn on'); Confirm-Dialog; Wait-Text 'DNSSEC is on.' }
  Step 'features: unlocked and locked are shown' {
    Select-Item (Get-Id 'FeaturesTab'); Wait-Text 'Needs the "SSL and Certificates" permission'
    $expander = Wait-Until { $script:window.FindAll($Tree, [System.Windows.Automation.PropertyCondition]::new($A::NameProperty, 'Zone settings')) | Where-Object { $_.GetSupportedPatterns().ProgrammaticName -contains 'ExpandCollapsePatternIdentifiers.Pattern' } | Select-Object -First 1 } 'the Zone settings section'
    (Use-Pattern $expander ([System.Windows.Automation.ExpandCollapsePattern])).Expand()
  }
  Step 'features: change a setting' {
    (Use-Pattern (Get-Id 'Setting_always_use_https') ([System.Windows.Automation.TogglePattern])).Toggle(); Wait-Text 'Always use https is on.*'
  }
  Step 'restore the first copy' {
    Select-Item (Get-Id 'RestoreTab'); Wait-Text '*6 records*'
    $compare = Wait-Until { $script:window.FindAll($Tree, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -like 'Compare: *' } | Select-Object -Last 1 } 'Compare'
    Press $compare; Wait-Text 'Go back to*'; Confirm-Dialog; Wait-Text 'Restored to*'; Wait-Text 'Active, 6 records'
    Press (Get-Id 'UndoButton'); Wait-Text 'Undone.'; Wait-Text 'Active, 8 records'
  }
  Step 'several records: change together, undo together' {
    Select-Item (Get-Id 'RecordsTab'); Press (Get-Id 'SelectButton'); Wait-Text '0 selected'
    if ((Get-Id 'BulkDelete').Current.IsEnabled) { throw 'Delete was on with nothing selected' }
    Add-Selection 'A record, ftp.example.com*'; Add-Selection 'A record, api.example.com*'; Wait-Text '2 selected'
    Press (Get-Id 'BulkDelete'); Confirm-Question 'Delete 2 records on example.com?'; Wait-Text '2 changes made on example.com.'; Wait-Gone 'A record, ftp.example.com*'
    Press (Get-Id 'UndoButton'); Wait-Text 'Undone.'; Wait-Text 'Active, 8 records'; $null = Get-Row 'A record, ftp.example.com*'
  }
  Step 'several records: copy to another domain' {
    Press (Get-Id 'SelectButton'); Add-Selection 'A record, ftp.example.com*'; Press (Get-Id 'BulkCopy'); Confirm-Question 'Copy 1 record'
    Confirm-Question 'Copy 1 record from example.com on *'; Wait-Text '1 change made on example.*'; Press (Get-Id 'UndoButton'); Wait-Text 'Undone.'
  }
  Step 'email: a missing address is explained, and nothing changes' {
    Press (Get-Id 'EmailButton'); $box = Get-Id 'EmailService'; (Use-Pattern $box ([System.Windows.Automation.ExpandCollapsePattern])).Expand(); Select-Item (Get-Named 'Microsoft 365')
    $null = Get-Id 'Email_mx'; Confirm-Dialog; Wait-Text 'Paste the MX address*'; Press (Get-Named 'Cancel'); Wait-Gone 'Paste the MX address*'
  }
  Step 'email: set up Google Workspace, then undo' {
    Press (Get-Id 'EmailButton'); $null = Get-Id 'Email_dkim'; Confirm-Question 'Set up email'; Confirm-Question 'Set up Google Workspace on example.com?'
    Wait-Text '* made on example.com.'; $null = Get-Row 'MX record, example.com, 1 smtp.google.com*'; Press (Get-Id 'UndoButton'); Wait-Text 'Undone.'; Wait-Gone 'MX record, example.com, 1 smtp.google.com*'
  }
  Step 'changes made outside the app are shown until confirmed' {
    Select-Item (Get-Named 'example.org'); Wait-Text '2 records changed outside this app since*'; Press (Get-Id 'OutsideButton'); Wait-Text '*A nas  192.168.1.4*'
    Confirm-Dialog; Wait-Gone '*changed outside this app since*'
  }
  Step 'overview: what needs attention, and recent changes' {
    Select-Item (Get-Id 'OverviewItem'); Wait-Text '4 domains in 1 account, * to look at'; Wait-Text '*Set up Google Workspace on example.com (undone)'
    Press (Get-Like 'example.com: *'); Wait-Text 'Active, 8 records'
  }
  Step 'all features: search, view, and a locked one names its permission' {
    Select-Item (Get-Id 'ExploreItem'); $null = Get-Row '*, For a domain, * action*'
    Set-Text 'FindBox' 'DNSSEC Details'; Select-Item (Get-Row 'DNSSEC Details, View*'); Press (Get-Id 'RunButton'); $null = Get-Id 'ResultBox'
    Set-Text 'FindBox' 'List Page Rules'; Select-Item (Get-Row 'List Page Rules, View*'); Press (Get-Id 'RunButton'); Wait-Text "Your key can't do this.*Page Rules Read*"
  }
  Step 'all features: nothing can be bought' {
    Set-Text 'FindBox' 'Zone Subscription'; $null = Get-Row 'Zone Subscription Details, View*'
    foreach ($word in 'Create Zone Subscription', 'Create Registration', 'Pay Invoice') { Set-Text 'FindBox' $word; Wait-Gone "$word, *" }
  }
  Step 'all features: a change is reviewed first, then logged' {
    Set-Text 'FindBox' 'Purge Cached Content'; Select-Item (Get-Row 'Purge Cached Content, *'); Set-Text 'RequestBody' '{'; Press (Get-Id 'RunButton'); Wait-Text "The details aren't valid JSON*"
    Set-Text 'RequestBody' '{"purge_everything": true}'; Press (Get-Id 'RunButton'); Wait-Text 'Domain: example.com*'; Confirm-Dialog; Wait-Text 'Done.'
  }
  Step 'history lists the changes' { Select-Item (Get-Id 'HistoryItem'); Wait-Text 'Changed setting always use https*'; Wait-Text 'Changed DNSSEC*'; Wait-Text 'Purge Cached Content for example.com'; Wait-Text '2 changed outside this app on example.org' }
  Step 'leave the sample account' { Select-Item (Get-Id 'AccountItem'); Press (Get-Named 'Leave'); $null = Get-Id 'KeyBox' }

  # Test keys that start with "sample-" open separate pretend accounts.
  function Connect-Key([string]$Key) { Set-Text 'KeyBox' $Key; Press (Get-Id 'ConnectButton'); Wait-Text 'Active, 6 records' }
  function Open-Accounts { Select-Item (Get-Id 'AccountItem'); $null = Get-Named 'Add account' }
  Step 'accounts: add two, each with its own history' {
    Connect-Key 'sample-account-one'
    Press-InRow 'A record, ftp.example.com*' 'Delete'; Confirm-Dialog; Wait-Text 'Deleted A ftp.example.com.'
    Open-Accounts; Press (Get-Named 'Add account'); Connect-Key 'sample-account-two'
    Select-Item (Get-Id 'HistoryItem'); Wait-Text '2 changed outside this app on example.org'; if (Get-Like 'Deleted A *') { throw 'It shows the other account''s history' }
  }
  Step 'accounts: switch' {
    Open-Accounts; Press (Get-Named 'Switch to Sample account'); Wait-Text 'Active, 6 records'
    Select-Item (Get-Id 'HistoryItem'); Wait-Text 'Deleted A ftp.example.com'
  }
  Step 'accounts: rename' { Open-Accounts; Press (Get-Named 'Rename Sample account'); Set-Text 'AccountName' 'Client A'; $null = Get-Id 'AccountColour'; Confirm-Dialog; $null = Get-Named 'Rename Client A' }
  Step 'accounts: every question names the account' { Press (Get-Named 'Remove Client A'); Wait-Text '* Account: Client A'; $null = Wait-Dialog; Press (Get-Named 'Cancel'); Wait-Gone '* Account: Client A' }
  Step 'overview: shows both accounts' {
    Select-Item (Get-Id 'OverviewItem'); Wait-Text '* domains in 2 accounts, *'; Press (Get-Id 'CheckButton'); Wait-Text 'Checked *'; Press (Get-Named 'Switch to Sample account (2)'); Wait-Text 'Active, 6 records'
    Open-Accounts; Press (Get-Named 'Switch to Client A'); Wait-Text 'Active, 6 records'; Open-Accounts
  }
  Step 'accounts: the same key is never saved twice' {
    Press (Get-Named 'Add account'); Connect-Key 'sample-account-one'; Open-Accounts
    $names = @($script:window.FindAll($Tree, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ -like 'Rename *' } | Select-Object -Unique)
    if ($names.Count -ne 2) { throw "expected 2 accounts, found: $($names -join ', ')" }
  }
  Step 'accounts: cancel adding goes back' { Press (Get-Named 'Add account'); Press (Get-Id 'CancelButton'); Wait-Text 'Active, 6 records' }
  Step 'accounts: remove one, and the other opens' {
    Open-Accounts; Press (Get-Named 'Remove Client A'); Confirm-Dialog; Wait-Text 'Active, 6 records'; Open-Accounts; Wait-Gone 'Rename Client A'; $null = Get-Named 'Rename Sample account (2)'
  }
  'All steps passed.'
} catch {
  "FAIL  $($_.Exception.Message)"
  if (-not $process.HasExited) { 'On screen: ' + (($script:window.FindAll($Tree, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } | Select-Object -Unique -First 70) -join ' | ') } else { "The app closed with code $($process.ExitCode)" }
  exit 1
} finally {
  if (-not $process.HasExited) { $process.Kill() }
}
exit 0

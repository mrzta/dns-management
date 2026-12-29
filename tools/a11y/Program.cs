// Lists what Microsoft's accessibility rules find wrong in a running app, one problem per line.   a11y <process id>
using Axe.Windows.Automation;

var scanner = ScannerFactory.CreateScanner(Config.Builder.ForProcessId(int.Parse(args[0])).WithOutputDirectory(Path.Combine(Path.GetTempPath(), "a11y")).Build());
for (var attempt = 1; ; attempt++)
{
    try
    {
        foreach (var error in scanner.Scan(null).WindowScanOutputs.SelectMany(w => w.Errors))
        {
            string? Get(string name) => error.Element.Properties.GetValueOrDefault(name);
            // Rules with a link describe known faults in Windows' own controls, and the input site is a pane Windows adds itself.
            var kind = error.Rule.FrameworkIssueLink is null && Get("ClassName") != "InputSiteWindowClass" ? "PROBLEM" : "KNOWN";
            Console.WriteLine($"{kind} {error.Rule.ID}: {error.Rule.Description} [{Get("ControlType")} name='{Get("Name")}' id='{Get("AutomationId")}' class='{Get("ClassName")}']");
        }
        return 0;
    }
    catch (Exception e) when (attempt < 3)
    {
        Console.Error.WriteLine($"Trying again: {e.Message}"); // Windows sometimes doesn't answer in time
        Thread.Sleep(1000);
    }
}

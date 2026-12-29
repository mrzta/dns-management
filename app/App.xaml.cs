using Microsoft.UI.Xaml;

namespace DnsManagement;

public partial class App : Application
{
    public static MainWindow Window { get; private set; } = null!;

    public App()
    {
        InitializeComponent();
        AppDomain.CurrentDomain.UnhandledException += (_, e) => ErrorLog.Write("fatal", e.ExceptionObject as Exception);
        TaskScheduler.UnobservedTaskException += (_, e) => ErrorLog.Write("background", e.Exception);
        // Last resort. Errors are normally shown where they happen.
        UnhandledException += (_, e) =>
        {
            e.Handled = true;
            ErrorLog.Write("unhandled", e.Exception);
            if (Window?.Content?.XamlRoot is { } root) _ = Ui.TellAsync(root, "Something went wrong", e.Message);
        };
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        Window = new MainWindow();
        Window.Activate();
    }
}

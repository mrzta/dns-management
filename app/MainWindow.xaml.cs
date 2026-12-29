using System.Runtime.InteropServices;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Graphics;

namespace DnsManagement;

public sealed partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(Bar);
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "App.ico"));
        FitToScreen();
        ShowStart();
        ShowVersion();
    }

    [LibraryImport("user32")]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    private static partial uint GetDpiForWindow(nint window);

    /// <summary>Window sizes are in physical pixels, so allow for display scaling and small screens.</summary>
    private void FitToScreen()
    {
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Nearest).WorkArea;
        var size = new SizeInt32(Math.Min((int)(1280 * scale), area.Width), Math.Min((int)(820 * scale), area.Height));
        AppWindow.MoveAndResize(new RectInt32(area.X + (area.Width - size.Width) / 2, area.Y + (area.Height - size.Height) / 2, size.Width, size.Height));
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            presenter.PreferredMinimumWidth = Math.Min((int)(720 * scale), area.Width);
            presenter.PreferredMinimumHeight = Math.Min((int)(480 * scale), area.Height);
        }
    }

    /// <summary>The version is always visible at the top. All updates come from the Microsoft Store.</summary>
    private void ShowVersion()
    {
        UpdateButton.Content = $"Version {typeof(MainWindow).Assembly.GetName().Version!.ToString(3)}";
        ToolTipService.SetToolTip(UpdateButton, "Get updates from the Microsoft Store");
    }

    private async void UpdateClicked(object sender, RoutedEventArgs e) =>
#if STORE
        await Windows.System.Launcher.LaunchUriAsync(new("ms-windows-store://downloadsandupdates"));
#else
        await Windows.System.Launcher.LaunchUriAsync(new("ms-windows-store://pdp/?ProductId=9MW867H7R9PQ"));
#endif

    public void OpenZone(Zone zone) => (Root.Content as ShellPage)?.Open(zone);

    public void ShowStart(StartRequest? request = null) => Root.Navigate(typeof(StartPage), request);

    /// <param name="accounts">Opens the Accounts page instead of the first domain.</param>
    public void ShowApp(bool accounts = false, string? zoneName = null)
    {
        Bar.Subtitle = Session.Current switch { { IsSample: true } => "Sample data", { IsOffline: true } => "Offline copy, view only", var s => s?.Account?.Label ?? "" };
        Root.Navigate(typeof(ShellPage), new ShellRequest(accounts, zoneName));
        Root.BackStack.Clear();
    }
}

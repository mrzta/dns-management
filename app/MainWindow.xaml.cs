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
        StartUpdates();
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

    // ---- Updates: always visible in the title bar, on every page ---------------------

    private static string CurrentVersion => typeof(MainWindow).Assembly.GetName().Version!.ToString(3);

#if STORE
    private void StartUpdates()
    {
        UpdateButton.Content = $"Version {CurrentVersion}";
        ToolTipService.SetToolTip(UpdateButton, "Check for updates in the Microsoft Store");
    }

    private async void UpdateClicked(object sender, RoutedEventArgs e) => await Windows.System.Launcher.LaunchUriAsync(new("ms-windows-store://downloadsandupdates"));
#else
    private static readonly TimeSpan CheckEvery = TimeSpan.FromHours(4);
    private readonly DispatcherTimer _updateTimer = new() { Interval = CheckEvery };
    private Update? _update;
    private bool _updating;

    private async void StartUpdates()
    {
        ToolTipService.SetToolTip(UpdateButton, "Check GitHub for a new version");
        _updateTimer.Tick += async (_, _) => await CheckForUpdateAsync();
        _updateTimer.Start();
        await CheckForUpdateAsync();
    }

    private async void UpdateClicked(object sender, RoutedEventArgs e)
    {
        if (_update is null) await CheckForUpdateAsync(asked: true);
        else await UpdateAsync();
    }

    private async Task CheckForUpdateAsync(bool asked = false)
    {
        if (_updating) return;
        if (_update is null) UpdateButton.Content = $"Version {CurrentVersion}, checking...";
        try { _update = await Updater.CheckAsync(); }
        catch (Exception)
        {
            // Being offline is normal, so only mention it when they asked.
            if (_update is null) UpdateButton.Content = $"Version {CurrentVersion}, check for updates";
            if (asked) Ui.Announce(UpdateBar, InfoBarSeverity.Warning, "Couldn't check for updates. Check your internet connection and try again.");
            return;
        }
        if (_update is null)
        {
            UpdateButton.Content = $"Version {CurrentVersion}, up to date";
            return;
        }
        UpdateButton.Content = $"Update to {_update.Version}";
        UpdateButton.Style = Ui.Style("AccentButtonStyle");
        UpdateBar.ActionButton = Ui.Button(Updater.IsInstalled ? "Update now" : "Get it from GitHub", UpdateAsync);
        Ui.Announce(UpdateBar, InfoBarSeverity.Informational, Updater.IsInstalled
            ? $"OpsDesk NS {_update.Version} is ready. The app will close, update and open again. Your key and history stay."
            : $"OpsDesk NS {_update.Version} is ready. Your key and history stay when you switch to it.");
    }

    private async Task UpdateAsync()
    {
        if (_update is not { } update || _updating) return;
        if (!Updater.IsInstalled)
        {
            await Windows.System.Launcher.LaunchUriAsync(new(Updater.ReleasePage));
            return;
        }
        _updating = true;
        UpdateBar.IsOpen = false;
        UpdateButton.IsEnabled = false;
        try
        {
            await Updater.InstallAsync(update, new Progress<int>(percent => UpdateButton.Content = $"Downloading {percent}%"));
            _updateTimer.Stop();
            Close(); // ends the app normally; Application.Exit() crashed here
        }
        catch (Exception e)
        {
            _updating = false;
            UpdateButton.IsEnabled = true;
            UpdateButton.Content = $"Update to {update.Version}";
            Ui.Announce(UpdateBar, InfoBarSeverity.Error, e is InvalidDataException ? e.Message : $"The update didn't finish, and nothing was changed. ({e.Message})");
        }
    }
#endif

    public void ShowStart() => Root.Navigate(typeof(StartPage));

    public void ShowApp()
    {
        Bar.Subtitle = Session.Current switch { { IsSample: true } => "Sample data", { IsOffline: true } => "Offline copy, view only", _ => "" };
        Root.Navigate(typeof(ShellPage));
        Root.BackStack.Clear();
    }
}

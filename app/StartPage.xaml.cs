using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Navigation;
using Windows.System;

namespace DnsManagement;

/// <summary>What the start page should do: open an account, add another, or by default open the last one used.</summary>
/// <param name="ZoneName">The domain to show once the account is open.</param>
public sealed record StartRequest(Account? Account = null, bool Adding = false, string? ZoneName = null);

public sealed partial class StartPage : Page
{
    private StartRequest _request = new();
    private Account? _account;

    public StartPage()
    {
        InitializeComponent();
        Loaded += async (_, _) => await StartAsync();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e) => _request = e.Parameter as StartRequest ?? new();

    private async Task StartAsync()
    {
        // Something is still open when adding or switching, so there is a way back to it.
        CancelButton.Visibility = Session.Current is null ? Visibility.Collapsed : Visibility.Visible;
        if (_request.Adding)
        {
            Heading.Text = "Add another account";
            SampleButton.Visibility = Visibility.Collapsed;
            KeyBox.Focus(FocusState.Programmatic);
            return;
        }
        try
        {
            var accounts = KeyStore.Accounts();
            _account = _request.Account ?? KeyStore.Last(accounts);
            foreach (var other in accounts.Where(a => a != _account))
            {
                var button = Ui.Button($"Open {other.Label}", () => { _account = other; return ConnectSavedAsync(); });
                button.HorizontalAlignment = HorizontalAlignment.Stretch;
                Others.Children.Add(button);
            }
        }
        catch (Exception e)
        {
            ErrorLog.Write("reading saved accounts", e);
            Ui.Announce(Problem, InfoBarSeverity.Warning, "Windows couldn't open your saved keys. Paste a key to continue.");
            return;
        }
        if (_account is not null) await ConnectSavedAsync();
    }

    private Task ConnectSavedAsync() => OpenAsync(() => Session.OpenAsync(_account!), hasSavedKey: true);

    private async Task OpenAsync(Func<Task> open, bool hasSavedKey = false)
    {
        Show(loading: true);
        try
        {
            await open();
            App.Window.ShowApp(zoneName: _request.ZoneName);
        }
        catch (CoreException e)
        {
            Ui.Announce(Problem, InfoBarSeverity.Error, hasSavedKey ? $"{_account!.Label}: {e.Message}" : e.Message);
            RetryButton.Visibility = hasSavedKey && e.Kind != "Auth" ? Visibility.Visible : Visibility.Collapsed;
            OfflineButton.Visibility = hasSavedKey && e.Kind == "Network" && Session.HasOfflineCopy(_account!) ? Visibility.Visible : Visibility.Collapsed;
            Show(loading: false);
            KeyBox.Focus(FocusState.Programmatic);
        }
        catch (Exception e)
        {
            ErrorLog.Write("connecting", e);
            Ui.Announce(Problem, InfoBarSeverity.Error, $"Something went wrong. ({e.Message})");
            Show(loading: false);
        }
    }

    private void Show(bool loading)
    {
        Spinner.Visibility = loading ? Visibility.Visible : Visibility.Collapsed;
        Form.Visibility = loading ? Visibility.Collapsed : Visibility.Visible;
    }

    private void KeyChanged(object sender, RoutedEventArgs e)
    {
        var key = KeyBox.Password.Trim();
        ConnectButton.IsEnabled = key.Length > 0;
        EmailBox.Visibility = KeyStore.NeedsEmail(key) ? Visibility.Visible : Visibility.Collapsed;
        Problem.IsOpen = false;
    }

    private async void KeyPressed(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter || !ConnectButton.IsEnabled) return;
        e.Handled = true;
        await ConnectAsync();
    }

    private async void ConnectClicked(object sender, RoutedEventArgs e) => await ConnectAsync();

    private Task ConnectAsync()
    {
        var key = KeyBox.Password.Trim();
        var email = KeyStore.NeedsEmail(key) ? EmailBox.Text : null;
        return OpenAsync(() => Session.AddAsync(key, email));
    }

    private void CancelClicked(object sender, RoutedEventArgs e) => App.Window.ShowApp();

    private async void RetryClicked(object sender, RoutedEventArgs e) => await ConnectSavedAsync();

    private async void OfflineClicked(object sender, RoutedEventArgs e) => await OpenAsync(() => Session.OpenOfflineAsync(_account!));

    private async void SampleClicked(object sender, RoutedEventArgs e) => await OpenAsync(Session.OpenSampleAsync);
}

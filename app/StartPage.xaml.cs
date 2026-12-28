using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace DnsManagement;

public sealed partial class StartPage : Page
{
    public StartPage()
    {
        InitializeComponent();
        Loaded += async (_, _) => await ConnectSavedAsync();
    }

    private async Task ConnectSavedAsync()
    {
        (string Key, string? Email)? found;
        try { found = KeyStore.Load(); }
        catch (Exception)
        {
            Ui.Announce(Problem, InfoBarSeverity.Warning, "Windows couldn't open your saved key. Paste it again to continue.");
            return;
        }
        if (found is not { } saved) return;
        await OpenAsync(() => Session.OpenAsync(saved.Key, saved.Email), hasSavedKey: true);
    }

    private async Task OpenAsync(Func<Task> open, bool hasSavedKey = false)
    {
        Show(loading: true);
        try
        {
            await open();
            App.Window.ShowApp();
        }
        catch (CoreException e)
        {
            Ui.Announce(Problem, InfoBarSeverity.Error, e.Message);
            RetryButton.Visibility = hasSavedKey && e.Kind != "Auth" ? Visibility.Visible : Visibility.Collapsed;
            OfflineButton.Visibility = e.Kind == "Network" && Session.HasOfflineCopy ? Visibility.Visible : Visibility.Collapsed;
            Show(loading: false);
            KeyBox.Focus(FocusState.Programmatic);
        }
        catch (Exception e)
        {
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
        return OpenAsync(async () =>
        {
            await Session.OpenAsync(key, email);
            try { KeyStore.Save(key, email); } // only after Cloudflare accepted it
            catch (Exception) { Session.Current!.KeySaved = false; }
        });
    }

    private async void RetryClicked(object sender, RoutedEventArgs e) => await ConnectSavedAsync();

    private async void OfflineClicked(object sender, RoutedEventArgs e) => await OpenAsync(Session.OpenOfflineAsync);

    private async void SampleClicked(object sender, RoutedEventArgs e) => await OpenAsync(Session.OpenSampleAsync);
}

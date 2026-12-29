using System.Diagnostics;
using System.Globalization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DnsManagement;

public sealed partial class AccountPage : Page
{
    public AccountPage()
    {
        InitializeComponent();
        Show();
    }

    private void Show()
    {
        Cards.Children.Clear();
        var session = Session.Current!;
        if (!session.IsSample)
        {
            foreach (var account in KeyStore.Accounts()) Cards.Children.Add(AccountCard(session, account));
            Cards.Children.Add(Ui.Card("\uE710", "Use another Cloudflare account", "Each account keeps its own domains, history and copies.",
                Ui.Button("Add account", () => { App.Window.ShowStart(new StartRequest(Adding: true)); return Task.CompletedTask; })));
            Cards.Children.Add(Ui.Heading(session.Account!.Label));
        }
        var (title, detail) = session.IsSample ? ("Sample data", "Nothing here is real, and changes disappear when you close the app.")
            : session.IsOffline ? ("Offline copy", "You're looking at the copy saved on this PC. Reopen the app when you're online to make changes.")
            : (string?)session.Key["type"] == "global" ? ("Global API Key", "This key can do anything in your Cloudflare account. An API token limited to your domains is safer.")
            : ("API token", Expiry((string?)session.Key["expires_on"]));
        Cards.Children.Add(Ui.Card("\uE8D7", title, detail));
        Cards.Children.Add(Ui.Card("\uE774", $"{session.Zones.Count} domains", $"{session.Zones.Count(z => z.CanEdit)} you can edit"));
        if (!session.KeySaved) Cards.Children.Add(Ui.Card("\uE7BA", "Your key isn't saved", "Windows couldn't save it, so you'll need to paste it again next time."));
        if (!session.IsSample)
        {
            Cards.Children.Add(Ui.Card("\uE8B7", "Local copies and history", "Kept only on this PC, for this account, so you can undo and restore.", Ui.Button("Delete", async () =>
            {
                if (!await Ui.ConfirmAsync(XamlRoot, "Delete local copies and history?", "You won't be able to undo earlier changes or restore older records. This can't be reversed. Your live domains aren't affected.", "Delete")) return;
                try { session.DeleteLocalData(); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { await Ui.TellAsync(XamlRoot, "Couldn't delete everything", "Some files are in use or protected. Close other copies of this app and try again."); }
            })));
        }
        if (session.IsSample)
        {
            Cards.Children.Add(Ui.Card("\uE7E8", "Leave sample data", "Go back and connect your own account.", Ui.Button("Leave", () =>
            {
                session.Close();
                App.Window.ShowStart();
                return Task.CompletedTask;
            })));
        }
        Cards.Children.Add(Ui.Card("\uE8A5", "Licences", "The open source software in this app", Ui.Button("Open", () =>
        {
            Process.Start(new ProcessStartInfo(Path.Combine(AppContext.BaseDirectory, "THIRD-PARTY-NOTICES.txt")) { UseShellExecute = true });
            return Task.CompletedTask;
        })));
    }

    private Border AccountCard(Session session, Account account)
    {
        var open = account == session.Account;
        List<Button> buttons = [];
        if (!open) buttons.Add(Ui.Button("Switch to", () => { App.Window.ShowStart(new StartRequest(account)); return Task.CompletedTask; }, accent: true));
        buttons.Add(Ui.Button("Rename", () => RenameAsync(session, account)));
        buttons.Add(Ui.Button("Remove", () => RemoveAsync(session, account)));
        foreach (var button in buttons) AutomationProperties.SetName(button, $"{button.Content} {account.Label}");
        return Ui.Card("\uE77B", account.Label, open ? "Open now" : "Saved on this PC", [.. buttons]);
    }

    private async Task RenameAsync(Session session, Account account)
    {
        var box = new TextBox { Text = account.Label, MaxLength = 60, Header = "Name" };
        AutomationProperties.SetAutomationId(box, "AccountName");
        var colour = new ComboBox { Header = "Colour", ItemsSource = AccountColours.Names, SelectedIndex = AccountColours.IndexOf(account), HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetAutomationId(colour, "AccountColour");
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(box);
        panel.Children.Add(colour);
        var dialog = new ContentDialog { Title = "Name and colour", Content = panel, PrimaryButtonText = "Save", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Primary };
        box.TextChanged += (_, _) => dialog.IsPrimaryButtonEnabled = box.Text.Trim().Length > 0;
        if (await Ui.ShowAsync(dialog, XamlRoot) != ContentDialogResult.Primary) return;
        AccountColours.Choose(account, colour.SelectedIndex);
        var renamed = KeyStore.Rename(account, box.Text);
        if (account == session.Account)
        {
            session.Account = renamed;
            KeyStore.Remember(renamed);
        }
        App.Window.ShowApp(accounts: true); // the name also shows in the menu and title
    }

    private async Task RemoveAsync(Session session, Account account)
    {
        if (!await Ui.ConfirmAsync(XamlRoot, $"Remove {account.Label}?", "Your domains stay exactly as they are, and the key keeps working until you delete it on Cloudflare. The change history stays on this PC, and comes back if you add the account again.", "Remove")) return;
        KeyStore.Remove(account);
        if (account != session.Account)
        {
            Show();
            return;
        }
        session.Close();
        App.Window.ShowStart();
    }

    private static string Expiry(string? date) =>
        DateTimeOffset.TryParse(date, CultureInfo.InvariantCulture, out var when) ? $"Expires {when.LocalDateTime:D}" : "Doesn't expire. You can set an end date on Cloudflare for extra safety.";
}

using System.Diagnostics;
using System.Globalization;
using Microsoft.UI.Xaml.Controls;

namespace DnsManagement;

public sealed partial class AccountPage : Page
{
    public AccountPage()
    {
        InitializeComponent();
        var session = Session.Current!;
        var (title, detail) = session.IsSample ? ("Sample data", "Nothing here is real, and changes disappear when you close the app.")
            : session.IsOffline ? ("Offline copy", "You're looking at the copy saved on this PC. Reopen the app when you're online to make changes.")
            : (string?)session.Key["type"] == "global" ? ("Global API Key", "This key can do anything in your Cloudflare account. An API token limited to your domains is safer.")
            : ("API token", Expiry((string?)session.Key["expires_on"]));
        Cards.Children.Add(Ui.Card("\uE8D7", title, detail));
        Cards.Children.Add(Ui.Card("\uE774", $"{session.Zones.Count} domains", $"{session.Zones.Count(z => z.CanEdit)} you can edit"));
        if (!session.KeySaved) Cards.Children.Add(Ui.Card("\uE7BA", "Your key isn't saved", "Windows couldn't save it, so you'll need to paste it again next time."));
        if (!session.IsSample)
        {
            Cards.Children.Add(Ui.Card("\uE8B7", "Local copies and history", "Kept only on this PC so you can undo and restore.", Ui.Button("Delete", async () =>
            {
                if (!await Ui.ConfirmAsync(XamlRoot, "Delete local copies and history?", "You won't be able to undo earlier changes or restore older records. This can't be reversed. Your live domains aren't affected.", "Delete")) return;
                try { Session.DeleteLocalData(); }
                catch (Exception e) when (e is IOException or UnauthorizedAccessException) { await Ui.TellAsync(XamlRoot, "Couldn't delete everything", "Some files are in use or protected. Close other copies of this app and try again."); }
            })));
        }
        Cards.Children.Add(Ui.Card("\uE7E8", session.IsSample ? "Leave sample data" : "Remove key from this PC",
            session.IsSample ? "Go back and connect your own account." : "Your domains stay exactly as they are. The key keeps working until you delete it on Cloudflare.",
            Ui.Button(session.IsSample ? "Leave" : "Remove", async () =>
            {
                if (!session.IsSample)
                {
                    if (!await Ui.ConfirmAsync(XamlRoot, "Remove your key?", "You'll need to paste it again to use the app. Your change history stays on this PC.", "Remove")) return;
                    KeyStore.Clear();
                }
                session.Close();
                App.Window.ShowStart();
            })));
        Cards.Children.Add(Ui.Card("\uE8A5", "Licences", "The open source software in this app", Ui.Button("Open", () =>
        {
            Process.Start(new ProcessStartInfo(Path.Combine(AppContext.BaseDirectory, "THIRD-PARTY-NOTICES.txt")) { UseShellExecute = true });
            return Task.CompletedTask;
        })));
    }

    private static string Expiry(string? date) =>
        DateTimeOffset.TryParse(date, CultureInfo.InvariantCulture, out var when) ? $"Expires {when.LocalDateTime:D}" : "Doesn't expire. You can set an end date on Cloudflare for extra safety.";
}

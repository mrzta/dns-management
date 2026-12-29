using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace DnsManagement;

/// <summary>Every account at a glance: what needs attention, and what changed recently.</summary>
public sealed partial class OverviewPage : Page
{
    private const int RecentShown = 12;

    /// <param name="Session">What is known about the account, live or from the copy on this PC. Null until it was checked once.</param>
    private sealed record View(Account? Account, Session? Session, string State);

    private readonly Session _session = Session.Current!;
    private readonly List<View> _views = [];
    private bool _left;

    public OverviewPage()
    {
        InitializeComponent();
        _session.ZoneLoaded += OnZoneLoaded;
        Loaded += async (_, _) => await RunAsync(live: false);
        Unloaded += (_, _) =>
        {
            _left = true;
            _session.ZoneLoaded -= OnZoneLoaded;
            foreach (var view in _views.Where(v => v.Session != _session)) view.Session?.Close();
        };
    }

    private void OnZoneLoaded(Zone zone) => ShowAccounts();

    private async void CheckClicked(object sender, RoutedEventArgs e) => await RunAsync(live: true);

    private async Task RunAsync(bool live)
    {
        CheckButton.IsEnabled = false;
        Busy.IsActive = true;
        try
        {
            foreach (var old in _views.Where(v => v.Session != _session)) old.Session?.Close();
            _views.Clear();
            _views.Add(new View(_session.Account, _session, _session.IsOffline ? "Copy on this PC" : "Open now"));
            var others = _session.IsSample ? [] : KeyStore.Accounts().Where(a => a != _session.Account).ToList();
            _views.AddRange(others.Select(a => new View(a, null, live ? "Checking..." : "Not checked yet")));
            ShowAccounts();
            if (live) await _session.CheckAllAsync();
            for (var i = 1; i < _views.Count && !_left; i++)
            {
                var account = _views[i].Account!;
                if (!live && !Session.HasOfflineCopy(account)) continue;
                try
                {
                    var peek = await Session.PeekAsync(account, live);
                    await peek.LoadAllAsync();
                    if (_left) { peek.Close(); return; }
                    _views[i] = new View(account, peek, live ? $"Checked {DateTime.Now:t}" : "From the last copy on this PC");
                }
                catch (Exception e)
                {
                    if (e is not CoreException) ErrorLog.Write("overview", e);
                    _views[i] = new View(account, null, e.Message);
                }
                ShowAccounts();
            }
            if (!_left) await ShowRecentAsync();
        }
        catch (Exception e)
        {
            // Leaving the page closes the accounts it was still reading.
            if (_left) return;
            ErrorLog.Write("overview", e);
            Summary.Text = $"Couldn't load everything. ({e.Message})";
        }
        finally
        {
            CheckButton.IsEnabled = true;
            Busy.IsActive = false;
        }
    }

    private void ShowAccounts()
    {
        if (_left) return;
        var zones = _views.Where(v => v.Session is not null).SelectMany(v => v.Session!.Zones).ToList();
        var attention = zones.Count(Needs);
        var summary = $"{zones.Count} domains in {_views.Count} account{(_views.Count == 1 ? "" : "s")}, {(attention == 0 ? "nothing needs attention" : $"{attention} to look at")}";
        if (zones.Any(z => !z.Loaded && z.Error is null)) Summary.Text = summary;
        else Ui.Update(Summary, summary); // read out once, when it is final
        Accounts.Children.Clear();
        foreach (var view in _views) Accounts.Children.Add(AccountView(view));
    }

    private static bool Needs(Zone zone) => zone.Error is not null || zone.Warnings + zone.OutsideCount > 0;

    private Border AccountView(View view)
    {
        var header = new Grid { ColumnSpacing = 12 };
        header.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        header.ColumnDefinitions.Add(new() { Width = new(1, GridUnitType.Star) });
        header.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        if (view.Account is not null) header.Children.Add(new Ellipse { Width = 12, Height = 12, Fill = AccountColours.BrushOf(view.Account), VerticalAlignment = VerticalAlignment.Center });
        var name = new StackPanel();
        name.Children.Add(Ui.Heading(view.Account?.Label ?? "Sample data"));
        name.Children.Add(Ui.Text(view.State));
        Grid.SetColumn(name, 1);
        header.Children.Add(name);
        if (view.Session != _session)
        {
            var open = Ui.Button("Switch to", () => { App.Window.ShowStart(new StartRequest(view.Account)); return Task.CompletedTask; });
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(open, $"Switch to {view.Account!.Label}");
            Grid.SetColumn(open, 2);
            header.Children.Add(open);
        }
        var panel = new StackPanel { Spacing = 8 };
        panel.Children.Add(header);
        if (view.Session is { } session)
        {
            var attention = session.Zones.Where(Needs).ToList();
            if (session.Zones.Any(z => !z.Loaded && z.Error is null)) panel.Children.Add(Ui.Text("Loading domains..."));
            else if (attention.Count == 0) panel.Children.Add(Ui.Text(session.Zones.Count == 0 ? "No domains." : $"All {session.Zones.Count} domains look good."));
            foreach (var zone in attention) panel.Children.Add(ZoneView(view, zone));
        }
        return new Border { Style = Ui.Style("Card"), Child = panel };
    }

    private Button ZoneView(View view, Zone zone)
    {
        List<string> reasons = [];
        if (zone.Error is not null) reasons.Add(zone.Error);
        if (zone.OutsideCount > 0) reasons.Add($"{zone.OutsideCount} changed outside this app");
        if (zone.Warnings > 0) reasons.Add($"{zone.Warnings} health warning{(zone.Warnings == 1 ? "" : "s")}");
        var row = Ui.Button($"{zone.Name}: {string.Join(", ", reasons)}", () =>
        {
            if (view.Session == _session) App.Window.OpenZone(zone);
            else App.Window.ShowStart(new StartRequest(view.Account, ZoneName: zone.Name));
            return Task.CompletedTask;
        });
        row.HorizontalAlignment = HorizontalAlignment.Stretch;
        row.HorizontalContentAlignment = HorizontalAlignment.Left;
        return row;
    }

    private async Task ShowRecentAsync()
    {
        var all = new List<(long Time, string Text)>();
        foreach (var view in _views.Where(v => v.Session is not null))
        {
            var entries = (await view.Session!.CallAsync("history"))!.AsArray().Take(RecentShown);
            var account = _views.Count > 1 ? $"{view.Account?.Label}  " : "";
            all.AddRange(entries.Select(e => ((long)e!["time"]!, $"{DateTimeOffset.FromUnixTimeMilliseconds((long)e["time"]!).LocalDateTime:g}  {account}{HistoryPage.Title(e)}")));
        }
        if (_left) return;
        Recent.Children.Clear();
        if (all.Count == 0) Recent.Children.Add(Ui.Text("No changes yet."));
        foreach (var (_, text) in all.OrderByDescending(e => e.Time).Take(RecentShown)) Recent.Children.Add(Ui.Text(text));
    }
}

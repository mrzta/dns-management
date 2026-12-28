using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DnsManagement;

/// <summary>Where a search result or menu item leads.</summary>
public sealed record ZoneTarget(Zone Zone, string Filter = "");

public sealed partial class ShellPage : Page
{
    private sealed record Suggestion(string Label, ZoneTarget Target)
    {
        public override string ToString() => Label;
    }

    private readonly Session _session = Session.Current!;
    private readonly Dictionary<Zone, NavigationViewItem> _items = [];

    public ShellPage()
    {
        InitializeComponent();
        Nav.MenuItems.Add(new NavigationViewItemHeader { Content = "Domains" });
        foreach (var zone in _session.Zones)
        {
            var item = new NavigationViewItem { Content = zone.Name, Tag = zone, Icon = new FontIcon { Glyph = "\uE774" } };
            _items[zone] = item;
            Nav.MenuItems.Add(item);
        }
        _session.ZoneLoaded += UpdateBadge;
        Unloaded += (_, _) => _session.ZoneLoaded -= UpdateBadge;
        Loaded += async (_, _) =>
        {
            if (_session.Zones.Count == 0) Empty.Visibility = Visibility.Visible;
            else Nav.SelectedItem = _items[_session.Zones[0]];
            await _session.LoadAllAsync();
        };
    }

    private void UpdateBadge(Zone zone)
    {
        var item = _items[zone];
        item.InfoBadge = zone.Warnings > 0 ? new InfoBadge { Value = zone.Warnings } : null;
        ToolTipService.SetToolTip(item, zone.Error ?? $"{zone.Records.Count} records, {zone.Warnings} to look at");
    }

    private void NavChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        Empty.Visibility = Visibility.Collapsed;
        if (ReferenceEquals(args.SelectedItem, ExploreItem)) Body.Navigate(typeof(ExplorePage));
        else if (ReferenceEquals(args.SelectedItem, HistoryItem)) Body.Navigate(typeof(HistoryPage));
        else if (ReferenceEquals(args.SelectedItem, AccountItem)) Body.Navigate(typeof(AccountPage));
        else if (args.SelectedItem is NavigationViewItem { Tag: Zone zone }) Body.Navigate(typeof(ZonePage), new ZoneTarget(zone));
    }

    private void SearchChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        if (args.Reason != AutoSuggestionBoxTextChangeReason.UserInput) return;
        var text = sender.Text.Trim();
        sender.ItemsSource = text.Length == 0 ? null : Find(text).Take(12).ToList();
    }

    private IEnumerable<Suggestion> Find(string text)
    {
        var zones = _session.Zones.Where(z => Has(z.Name)).Select(z => new Suggestion(z.Name, new(z)));
        var records = _session.Zones.SelectMany(z => z.Records.Select(r => new RecordRow(r, z)))
            .Where(r => Has(r.FullName) || Has(r.Value))
            .Select(r => new Suggestion($"{r.Type}  {r.FullName}  \u2192  {r.Value}", new(r.Zone, r.FullName)));
        return zones.Concat(records);
        bool Has(string value) => value.Contains(text, StringComparison.OrdinalIgnoreCase);
    }

    private void SearchSubmitted(AutoSuggestBox sender, AutoSuggestBoxQuerySubmittedEventArgs args)
    {
        if ((args.ChosenSuggestion as Suggestion ?? Find(args.QueryText.Trim()).FirstOrDefault()) is not { } found) return;
        sender.Text = "";
        sender.ItemsSource = null;
        Nav.SelectionChanged -= NavChanged;
        Nav.SelectedItem = _items[found.Target.Zone];
        Nav.SelectionChanged += NavChanged;
        Body.Navigate(typeof(ZonePage), found.Target);
    }
}

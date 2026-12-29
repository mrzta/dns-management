using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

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

    private bool _showAccounts;

    protected override void OnNavigatedTo(NavigationEventArgs e) => _showAccounts = e.Parameter is true;

    public ShellPage()
    {
        InitializeComponent();
        // One key can reach several Cloudflare accounts, so show which domain belongs to which.
        var groups = _session.Zones.GroupBy(z => z.AccountName).OrderBy(g => g.Key, StringComparer.CurrentCultureIgnoreCase).ToList();
        if (groups.Count == 0) Nav.MenuItems.Add(new NavigationViewItemHeader { Content = "Domains" });
        foreach (var group in groups)
        {
            Nav.MenuItems.Add(new NavigationViewItemHeader { Content = groups.Count == 1 ? "Domains" : group.Key });
            foreach (var zone in group)
            {
                var item = new NavigationViewItem { Content = zone.Name, Tag = zone, Icon = new FontIcon { Glyph = "\uE774" } };
                _items[zone] = item;
                Nav.MenuItems.Add(item);
            }
        }
        ShowAccounts();
        _session.ZoneLoaded += UpdateBadge;
        Unloaded += (_, _) => _session.ZoneLoaded -= UpdateBadge;
        Loaded += async (_, _) =>
        {
            if (_showAccounts) Nav.SelectedItem = AccountItem;
            else if (_session.Zones.Count == 0) Empty.Visibility = Visibility.Visible;
            else Nav.SelectedItem = _items.Values.First();
            await _session.LoadAllAsync();
        };
    }

    /// <summary>An entry in the account menu. No account means "add another".</summary>
    private sealed record Choice(Account? Account)
    {
        public override string ToString() => Account?.Label ?? "Add another account...";
    }

    private void ShowAccounts()
    {
        if (_session.Account is not { } current)
        {
            AccountBox.Visibility = Visibility.Collapsed;
            return;
        }
        var saved = KeyStore.Accounts();
        if (!saved.Contains(current)) saved.Insert(0, current); // couldn't be saved, but is open
        var choices = saved.Select(a => new Choice(a)).Append(new Choice((Account?)null)).ToList();
        AccountBox.ItemsSource = choices;
        AccountBox.SelectedIndex = saved.IndexOf(current);
        AccountBox.SelectionChanged += (_, _) =>
        {
            if (AccountBox.SelectedItem is not Choice choice || choice.Account == current) return;
            App.Window.ShowStart(new StartRequest(choice.Account, Adding: choice.Account is null));
        };
    }

    // The narrow menu only has room for icons.
    private void PaneOpening(NavigationView sender, object args) => AccountBox.Visibility = _session.Account is null ? Visibility.Collapsed : Visibility.Visible;
    private void PaneClosing(NavigationView sender, NavigationViewPaneClosingEventArgs args) => AccountBox.Visibility = Visibility.Collapsed;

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

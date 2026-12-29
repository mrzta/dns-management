using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;

namespace DnsManagement;

/// <summary>Where a search result or menu item leads.</summary>
public sealed record ZoneTarget(Zone Zone, string Filter = "");

/// <param name="Accounts">Open the Accounts page.</param>
/// <param name="ZoneName">Open this domain instead of the first one.</param>
public sealed record ShellRequest(bool Accounts = false, string? ZoneName = null);

/// <summary>An entry in the account menu. No account means "add another".</summary>
public sealed partial class AccountChoice(Account? account)
{
    public Account? Account { get; } = account;
    public string Label => Account?.Label ?? "Add another account...";
    public Brush Brush => Account is null ? new SolidColorBrush(Microsoft.UI.Colors.Transparent) : AccountColours.BrushOf(Account);
    public override string ToString() => Label;
}

public sealed partial class ShellPage : Page
{
    private sealed record Suggestion(string Label, ZoneTarget Target)
    {
        public override string ToString() => Label;
    }

    private readonly Session _session = Session.Current!;
    private readonly Dictionary<Zone, NavigationViewItem> _items = [];

    private readonly NavigationViewItem _overview = new() { Content = "Overview", Icon = new FontIcon { Glyph = "\uE80F" } };
    private readonly DispatcherTimer _watch = new() { Interval = TimeSpan.FromMinutes(15) };
    private ShellRequest _request = new();

    protected override void OnNavigatedTo(NavigationEventArgs e) => _request = e.Parameter as ShellRequest ?? new();

    public ShellPage()
    {
        InitializeComponent();
        AutomationProperties.SetAutomationId(_overview, "OverviewItem");
        Nav.MenuItems.Add(_overview);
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
        // Notices changes made elsewhere while the app stays open.
        _watch.Tick += async (_, _) => await _session.CheckAllAsync();
        if (!_session.IsOffline) _watch.Start();
        Unloaded += (_, _) =>
        {
            _watch.Stop();
            _session.ZoneLoaded -= UpdateBadge;
        };
        Loaded += async (_, _) =>
        {
            if (_request.Accounts) Nav.SelectedItem = AccountItem;
            else if (_items.Keys.FirstOrDefault(z => z.Name == _request.ZoneName) is { } wanted) Nav.SelectedItem = _items[wanted];
            else if (_session.Zones.Count == 0) Empty.Visibility = Visibility.Visible;
            else Nav.SelectedItem = _items.Values.First();
            await _session.LoadAllAsync();
        };
    }

    public void Open(Zone zone) => Nav.SelectedItem = _items[zone];

    private void ShowAccounts()
    {
        if (_session.Account is not { } current)
        {
            AccountBox.Visibility = Visibility.Collapsed;
            return;
        }
        AccountStripe.Background = AccountColours.BrushOf(current);
        AccountStripe.Visibility = Visibility.Visible;
        var saved = KeyStore.Accounts();
        if (!saved.Contains(current)) saved.Insert(0, current); // couldn't be saved, but is open
        var choices = saved.Select(a => new AccountChoice(a)).Append(new AccountChoice(null)).ToList();
        AccountBox.ItemsSource = choices;
        AccountBox.SelectedIndex = saved.IndexOf(current);
        AccountBox.SelectionChanged += (_, _) =>
        {
            if (AccountBox.SelectedItem is not AccountChoice choice || choice.Account == current) return;
            App.Window.ShowStart(new StartRequest(choice.Account, Adding: choice.Account is null));
        };
    }

    // The narrow menu only has room for icons.
    private void PaneOpening(NavigationView sender, object args) => AccountBox.Visibility = _session.Account is null ? Visibility.Collapsed : Visibility.Visible;
    private void PaneClosing(NavigationView sender, NavigationViewPaneClosingEventArgs args) => AccountBox.Visibility = Visibility.Collapsed;

    private void UpdateBadge(Zone zone)
    {
        var item = _items[zone];
        var attention = zone.Warnings + zone.OutsideCount;
        item.InfoBadge = attention > 0 ? new InfoBadge { Value = attention } : null;
        var tip = zone.Error ?? $"{zone.Records.Count} records, {attention} to look at{(zone.OutsideCount > 0 ? $", {zone.OutsideCount} changed outside this app" : "")}";
        ToolTipService.SetToolTip(item, tip);
        AutomationProperties.SetHelpText(item, tip); // badges aren't read out
    }

    private void NavChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        Empty.Visibility = Visibility.Collapsed;
        if (ReferenceEquals(args.SelectedItem, _overview)) Body.Navigate(typeof(OverviewPage));
        else if (ReferenceEquals(args.SelectedItem, ExploreItem)) Body.Navigate(typeof(ExplorePage));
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

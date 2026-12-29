using System.Text.Json.Nodes;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Microsoft.Windows.Storage.Pickers;

namespace DnsManagement;

public sealed partial class ZonePage : Page
{
    private const string AllTypes = "All types";

    private readonly Session _session = Session.Current!;
    private Zone _zone = null!;
    private bool _featuresLoaded;
    private string? _undoId;
    private Zone? _undoZone;
    private int _focusRow = -1; // where the keyboard goes once the list is rebuilt

    public ZonePage() => InitializeComponent();

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        var target = (ZoneTarget)e.Parameter;
        _zone = target.Zone;
        Heading.Text = _zone.Name;
        FilterBox.Text = target.Filter;
        _session.ZoneLoaded += OnZoneLoaded;
        Show();
        if (!_zone.Loaded) _ = RunAsync(() => _session.LoadAsync(_zone));
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e) => _session.ZoneLoaded -= OnZoneLoaded;

    private void OnZoneLoaded(Zone zone)
    {
        if (zone == _zone) Show();
    }

    // ---- Showing ----------------------------------------------------------

    private void Show()
    {
        var status = (string?)_zone.Info["status"] == "active" ? "Active" : "Not active yet";
        Summary.Text = _zone.Loaded ? $"{status}, {_zone.Records.Count} records{(_zone.CanEdit ? "" : ", view only")}" : _zone.Error ?? "Loading...";
        AddButton.IsEnabled = SelectButton.IsEnabled = EmailButton.IsEnabled = _zone.Loaded && _zone.CanEdit;
        ShowOutside();
        if (_zone.Error is not null) Say(_zone.Error, InfoBarSeverity.Error);
        else if (!_zone.HasLocalCopy) Say("Couldn't save a copy of this domain on this PC, so Restore won't include how it is now. Check your free disk space.", InfoBarSeverity.Warning);
        HealthTab.Text = _zone.Warnings > 0 ? $"Health ({_zone.Warnings})" : "Health";

        var selected = TypeBox.SelectedItem as string ?? AllTypes;
        string[] types = [AllTypes, .. _zone.Records.Select(r => (string)r["type"]!).Distinct().Order()];
        TypeBox.ItemsSource = types;
        TypeBox.SelectedItem = types.Contains(selected) ? selected : AllTypes;
        ShowRecords();
        ShowHealth();
    }

    private void ShowRecords()
    {
        var text = FilterBox.Text.Trim();
        var type = TypeBox.SelectedItem as string ?? AllTypes;
        var rows = _zone.Records.Select(r => new RecordRow(r, _zone))
            .Where(r => (type == AllTypes || r.Type == type) && (Has(r.FullName) || Has(r.Value) || Has(r.Comment))).ToList();
        var scroller = FindScroller(List);
        var offset = scroller?.VerticalOffset ?? 0;
        if (FocusedRow() is >= 0 and var at) _focusRow = at;
        List.ItemsSource = rows;
        if (offset > 0) DispatcherQueue.TryEnqueue(() => scroller!.ChangeView(null, offset, null, true)); // keep their place
        if (_focusRow >= 0) DispatcherQueue.TryEnqueue(DispatcherQueuePriority.Low, FocusRow);
        NoRecords.Text = _zone.Records.Count == 0 ? "No records yet. Choose Add record to create the first one." : "Nothing matches your filter.";
        NoRecords.Visibility = _zone.Loaded && rows.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        bool Has(string value) => value.Contains(text, StringComparison.OrdinalIgnoreCase);
    }

    private void FocusRow()
    {
        if (_focusRow < 0 || List.Items.Count == 0) return;
        var at = Math.Min(_focusRow, List.Items.Count - 1);
        List.ScrollIntoView(List.Items[at]);
        List.UpdateLayout(); // rows only exist after this
        if (List.ContainerFromIndex(at) is Control row && row.Focus(FocusState.Programmatic)) _focusRow = -1;
    }

    /// <summary>The row the keyboard is in, or -1.</summary>
    private int FocusedRow()
    {
        var at = XamlRoot is null ? null : FocusManager.GetFocusedElement(XamlRoot) as DependencyObject;
        while (at is not null and not ListViewItem) at = VisualTreeHelper.GetParent(at);
        return at is null ? -1 : List.IndexFromContainer(at);
    }

    private static ScrollViewer? FindScroller(DependencyObject parent)
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            if ((child as ScrollViewer ?? FindScroller(child)) is { } found) return found;
        }
        return null;
    }

    private void ShowHealth()
    {
        HealthList.Children.Clear();
        if (!_zone.Loaded) return;
        if (_zone.Issues.Count == 0) HealthList.Children.Add(Ui.Card("\uE73E", "Everything looks good", "No problems found with this domain."));
        foreach (var issue in _zone.Issues)
        {
            var actions = new List<UIElement>();
            if (issue["fix"] is { } fix && _zone.CanEdit)
            {
                actions.Add(Ui.Button("Review fix", () => EditAsync(null, fix), accent: true, about: (string?)issue["title"]));
            }
            var glyph = (string?)issue["level"] == "warning" ? "\uE7BA" : "\uE946";
            HealthList.Children.Add(Ui.Card(glyph, (string)issue["title"]!, (string)issue["detail"]!, [.. actions]));
        }
        if (_zone.Dnssec is { } dnssec) HealthList.Children.Add(DnssecCard(dnssec));
        var servers = _zone.Info["name_servers"] as JsonArray ?? [];
        HealthList.Children.Add(Ui.Card("\uE968", "Nameservers", string.Join(", ", servers.Select(s => (string?)s))));
    }

    private Border DnssecCard(JsonNode dnssec)
    {
        var on = (string?)dnssec["status"] is "active" or "pending";
        var detail = on ? $"On. Add this DS record where you bought the domain, if you haven't yet:\n{(string?)dnssec["ds"]}" : "Off. Turning it on stops attackers from forging DNS answers for this domain.";
        if (!_zone.CanEdit) return Ui.Card("\uE72E", "DNSSEC", detail);
        return Ui.Card("\uE72E", "DNSSEC", detail, Ui.Button(on ? "Turn off" : "Turn on", async () =>
        {
            var message = on
                ? "First remove the DS record where you bought the domain, and wait a day. If you turn DNSSEC off while that record still exists, your website and email will stop working for many people."
                : "Cloudflare will create a DS record. DNSSEC starts protecting the domain once you add that record where you bought the domain.";
            if (!await AskAsync($"Turn {(on ? "off" : "on")} DNSSEC for {_zone.Name}?", message, on ? "I removed it, turn off" : "Turn on")) return;
            await RunAsync(async () =>
            {
                await _session.CallAsync("set_dnssec", ("zone_id", _zone.Id), ("on", !on));
                await _session.LoadAsync(_zone);
                Say($"DNSSEC is {(on ? "off" : "on")}.");
            });
        }));
    }

    private async Task ShowFeaturesAsync()
    {
        _featuresLoaded = true;
        FeatureList.Children.Clear();
        await RunAsync(async () =>
        {
            var features = (await _session.CallAsync("features", ("zone_id", _zone.Id)))!.AsArray().Select(f => f!).ToList();
            var available = features.Where(f => (string?)f["state"] == "available").ToList();
            var locked = features.Where(f => (string?)f["state"] == "locked").ToList();
            var failed = features.Where(f => (string?)f["state"] == "error").ToList();
            FeatureList.Children.Add(Ui.Heading("Ready to use"));
            FeatureList.Children.Add(Ui.Card("\uE8A5", "DNS records", _zone.CanEdit ? "View and edit" : "View only"));
            foreach (var feature in available) FeatureList.Children.Add(FeatureView(feature));
            foreach (var feature in failed) FeatureList.Children.Add(Ui.Card("\uE783", (string)feature["title"]!, (string?)feature["data"] ?? ""));
            if (locked.Count == 0) return;
            FeatureList.Children.Add(Ui.Heading("Locked"));
            FeatureList.Children.Add(Ui.Text("Your key doesn't include these. To unlock one, edit your key on Cloudflare and add the permission shown, then refresh."));
            FeatureList.Children.Add(new HyperlinkButton { Content = "Edit my key on Cloudflare", NavigateUri = new("https://dash.cloudflare.com/profile/api-tokens") });
            foreach (var feature in locked) FeatureList.Children.Add(Ui.Card("\uE72E", (string)feature["title"]!, $"Needs the \"{(string?)feature["permission"]}\" permission"));
        });
    }

    private Expander FeatureView(JsonNode feature)
    {
        var id = (string)feature["id"]!;
        var body = new StackPanel { Spacing = 8 };
        if (id == "settings")
        {
            body.Children.Add(Ui.Button("Clear cache", ClearCacheAsync));
            foreach (var setting in feature["data"] as JsonArray ?? []) body.Children.Add(SettingView(setting!));
        }
        else
        {
            body.Children.Add(Ui.Text(Describe(feature["data"])));
        }
        return new Expander { Header = (string)feature["title"]!, Content = body, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch };
    }

    private UIElement SettingView(JsonNode setting)
    {
        var id = (string)setting["id"]!;
        var name = Words(id);
        var value = setting["value"] is JsonValue v && v.TryGetValue(out string? s) ? s : null;
        if (value is not ("on" or "off") || (bool?)setting["editable"] == false) return Ui.Text($"{name}: {Describe(setting["value"])}");
        var toggle = new ToggleSwitch { Header = name, IsOn = value == "on" };
        AutomationProperties.SetAutomationId(toggle, "Setting_" + id);
        toggle.Toggled += Changed;
        return toggle;

        async void Changed(object sender, RoutedEventArgs e)
        {
            toggle.IsEnabled = false;
            var on = toggle.IsOn;
            var saved = await RunAsync(async () =>
            {
                await _session.CallAsync("set_setting", ("zone_id", _zone.Id), ("name", id), ("value", on ? "on" : "off"));
                Say($"{name} is {(on ? "on" : "off")}. You can undo this from History.");
            });
            if (!saved)
            {
                toggle.Toggled -= Changed;
                toggle.IsOn = !on;
                toggle.Toggled += Changed;
            }
            toggle.IsEnabled = true;
        }
    }

    // ---- Restoring --------------------------------------------------------------

    private async Task ShowRestoreAsync()
    {
        RestoreList.Children.Clear();
        RestoreList.Children.Add(Ui.Text("This PC keeps a copy of your records each time the app sees a change, including changes made elsewhere. Pick one to see what's different before going back."));
        await RunAsync(async () =>
        {
            var copies = (await _session.CallAsync("snapshots", ("zone_id", _zone.Id)))!.AsArray().Select(c => c!).ToList();
            for (var i = 0; i < copies.Count; i++)
            {
                var (id, when) = ((string)copies[i]["id"]!, DateTimeOffset.FromUnixTimeMilliseconds((long)copies[i]["time"]!).LocalDateTime);
                UIElement[] actions = i > 0 && _zone.CanEdit ? [Ui.Button("Compare", () => RestoreAsync(id, when), about: $"{when:G}")] : [];
                RestoreList.Children.Add(Ui.Card("\uE81C", when.ToString("f"), $"{copies[i]["count"]} records{(i == 0 ? ", latest" : "")}", actions));
            }
        });
    }

    private async Task RestoreAsync(string id, DateTime when)
    {
        JsonNode? diff = null;
        if (!await RunAsync(async () => diff = await _session.CallAsync("compare", ("zone_id", _zone.Id), ("snapshot_id", id)))) return;
        var lines = DiffLines(diff!, _zone, "Add back", "Change", "Delete");
        var count = lines.Count;
        var skipped = diff!["skipped"]!.AsArray().Select(r => "  " + Line(r!, _zone)).ToList();
        if (skipped.Count > 0) lines.Add("Different, but managed by Cloudflare, so this app can't restore them:\n" + string.Join("\n", skipped));
        if (count == 0)
        {
            Say(skipped.Count == 0 ? "Your records already match that copy." : "The only differences are in records Cloudflare manages, which this app can't restore.", InfoBarSeverity.Informational);
            return;
        }
        if (!await AskAsync($"Go back to how {_zone.Name} was on {when:g}?", string.Join("\n\n", lines), $"Make {count} change{(count == 1 ? "" : "s")}")) return;
        await RunAsync(async () =>
        {
            var reply = await _session.CallAsync("restore", ("zone_id", _zone.Id), ("snapshot_id", id), ("fingerprint", (string)diff["fingerprint"]!));
            Say($"Restored to {when:g}.", undoId: (string?)reply!["history_id"]);
        });
        await RunAsync(() => _session.LoadAsync(_zone));
        await ShowRestoreAsync();
    }

    private async Task ClearCacheAsync()
    {
        if (!await AskAsync($"Clear the cache for {_zone.Name}?", "Cloudflare will fetch fresh copies of everything from your server, so your site may be slower for a few minutes.", "Clear cache")) return;
        await RunAsync(async () =>
        {
            await _session.CallAsync("purge_cache", ("zone_id", _zone.Id));
            Say("Cache cleared.");
        });
    }

    private static string Words(string id) => char.ToUpperInvariant(id[0]) + id[1..].Replace('_', ' ');

    /// <summary>Turns any Cloudflare reply into readable lines.</summary>
    private static string Describe(JsonNode? data) => data switch
    {
        null => "Not set",
        JsonArray { Count: 0 } or JsonObject { Count: 0 } => "Nothing set up yet",
        JsonArray items => string.Join("\n", items.Select(i => i is JsonObject o ? (string?)(o["name"] ?? o["description"] ?? o["pattern"] ?? o["id"])?.ToString() ?? "Item" : Describe(i))),
        JsonObject fields => string.Join("\n", fields.Where(f => f.Value is JsonValue).Select(f => $"{Words(f.Key)}: {f.Value}")),
        _ => data.ToString(),
    };

    // ---- Changing -----------------------------------------------------------

    /// <summary>Runs work with a spinner and shows any problem. Returns whether it worked.</summary>
    private async Task<bool> RunAsync(Func<Task> work)
    {
        Busy.IsActive = true;
        try
        {
            await work();
            return true;
        }
        catch (Exception e)
        {
            if (e is not CoreException) ErrorLog.Write("domain page", e);
            Say(e is CoreException or IOException or UnauthorizedAccessException ? e.Message : $"Something went wrong. ({e.Message})", InfoBarSeverity.Error);
            return false;
        }
        finally { Busy.IsActive = false; }
    }

    private void Say(string message, InfoBarSeverity severity = InfoBarSeverity.Success, string? undoId = null, Zone? undoZone = null)
    {
        (_undoId, _undoZone) = (undoId, undoZone);
        UndoButton.Visibility = undoId is null ? Visibility.Collapsed : Visibility.Visible;
        Ui.Announce(Notice, severity, message);
    }

    /// <summary>Asks only while this domain is still on screen, so the question is never about another one.</summary>
    private Task<bool> AskAsync(string title, string message, string yes) => IsLoaded ? Ui.ConfirmAsync(XamlRoot, title, message, yes) : Task.FromResult(false);

    private async Task EditAsync(RecordRow? row, JsonNode? template = null)
    {
        if (!IsLoaded || !_zone.CanEdit || !_zone.Loaded) return;
        var dialog = new RecordDialog(_session, _zone, row?.Json ?? template, isNew: row is null);
        await Ui.ShowAsync(dialog, XamlRoot);
        if (dialog.HistoryId is not { } id) return;
        if (row is not null) _focusRow = List.Items.IndexOf(row);
        Say(row is null ? "Record added." : "Record saved.", undoId: id);
        await RunAsync(() => _session.LoadAsync(_zone));
    }

    private async Task DeleteAsync(RecordRow row)
    {
        if (!await AskAsync("Delete this record?", $"{row.Type}  {row.FullName}\n{row.Value}\n\nAnything using it will stop working. You can undo this from History.", "Delete")) return;
        _focusRow = List.Items.IndexOf(row);
        await RunAsync(async () =>
        {
            var reply = await _session.CallAsync("delete_record", ("zone_id", _zone.Id), ("record_id", row.Id), ("seen", (string?)row.Json["modified_on"]));
            Say($"Deleted {row.Type} {row.FullName}.", undoId: (string?)reply!["history_id"]);
            await _session.LoadAsync(_zone);
        });
    }

    private async void UndoClicked(object sender, RoutedEventArgs e)
    {
        if (_undoId is not { } id) return;
        _undoId = null;
        UndoButton.Visibility = Visibility.Collapsed;
        await RunAsync(async () =>
        {
            await _session.CallAsync("undo", ("history_id", id));
            var zone = _undoZone ?? _zone; // records may have been copied to another domain
            Say("Undone.");
            await _session.LoadAsync(zone);
        });
    }

    private async Task RefreshAsync()
    {
        await RunAsync(() => _session.LoadAsync(_zone));
        _featuresLoaded = false;
        if (Tabs.SelectedItem == FeaturesTab) await ShowFeaturesAsync();
        if (Tabs.SelectedItem == RestoreTab) await ShowRestoreAsync();
    }

    private async Task ExportAsync()
    {
        await RunAsync(async () =>
        {
            var text = (string)(await _session.CallAsync("export", ("zone_id", _zone.Id)))!;
            var picker = new FileSavePicker(App.Window.AppWindow.Id) { SuggestedFileName = $"{_zone.Name} {DateTime.Now:yyyy-MM-dd}" };
            picker.FileTypeChoices.Add("DNS zone file", [".txt"]);
            if (await picker.PickSaveFileAsync() is not { } file) return;
            await File.WriteAllTextAsync(file.Path, text);
            Say($"Saved to {file.Path}");
        });
    }

    // ---- Events ---------------------------------------------------------------

    private async void TabChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (RecordsPanel is null || HealthPanel is null || FeaturesPanel is null || RestorePanel is null) return; // still loading XAML
        RecordsPanel.Visibility = sender.SelectedItem == RecordsTab ? Visibility.Visible : Visibility.Collapsed;
        HealthPanel.Visibility = sender.SelectedItem == HealthTab ? Visibility.Visible : Visibility.Collapsed;
        FeaturesPanel.Visibility = sender.SelectedItem == FeaturesTab ? Visibility.Visible : Visibility.Collapsed;
        RestorePanel.Visibility = sender.SelectedItem == RestoreTab ? Visibility.Visible : Visibility.Collapsed;
        if (sender.SelectedItem == FeaturesTab && !_featuresLoaded) await ShowFeaturesAsync();
        if (sender.SelectedItem == RestoreTab) await ShowRestoreAsync();
    }

    private void FilterChanged(object sender, TextChangedEventArgs e) => ShowRecords();
    private void TypeChanged(object sender, SelectionChangedEventArgs e) => ShowRecords();
    private async void RefreshClicked(object sender, RoutedEventArgs e) => await RefreshAsync();
    private async void ExportClicked(object sender, RoutedEventArgs e) => await ExportAsync();
    private async void AddClicked(object sender, RoutedEventArgs e) => await EditAsync(null);
    private async void RecordClicked(object sender, ItemClickEventArgs e) => await EditAsync((RecordRow)e.ClickedItem);
    private async void EditClicked(object sender, RoutedEventArgs e) => await EditAsync((RecordRow)((Button)sender).Tag);
    private async void DeleteClicked(object sender, RoutedEventArgs e) => await DeleteAsync((RecordRow)((Button)sender).Tag);

    private async void RefreshKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        await RefreshAsync();
    }

    private async void AddKey(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        args.Handled = true;
        await EditAsync(null);
    }
}

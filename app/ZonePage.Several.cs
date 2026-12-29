using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DnsManagement;

/// <summary>Changes to several records at once, and changes made outside the app.</summary>
public sealed partial class ZonePage
{
    private static readonly int[] BulkTtls = [1, 300, 3600, 86400];

    // ---- Describing a set of changes --------------------------------------------------

    private static string Line(JsonNode record, Zone zone)
    {
        var row = new RecordRow(record, zone);
        var value = row.Value.Length > 80 ? row.Value[..80] + "..." : row.Value;
        return $"{row.Type} {row.Name}  {value}";
    }

    private static List<string> DiffLines(JsonNode diff, Zone zone, string add, string change, string remove) =>
    [
        .. diff["remove"]!.AsArray().Select(r => $"{remove}  {Line(r!, zone)}"),
        .. diff["change"]!.AsArray().Select(c => $"{change}  {Line(c!["from"]!, zone)}\n{RecordRow.Changes(c["changes"])}"),
        .. diff["add"]!.AsArray().Select(r => $"{add}  {Line(r!, zone)}"),
    ];

    /// <summary>Shows exactly what will change, makes the changes together, and offers to undo them together.</summary>
    private async Task<bool> ReviewAsync(Zone target, string title, JsonNode request, JsonArray? notes = null)
    {
        JsonNode? diff = null;
        if (!await RunAsync(async () => diff = await _session.CallAsync("preview_batch", ("zone_id", target.Id), ("request", request.DeepClone())))) return false;
        var lines = DiffLines(diff!, target, "Add", "Change", "Delete");
        var skipped = diff!["skipped"]!.AsArray().Select(s => $"{Line(s!["record"]!, target)}\n    {(string?)s["reason"]}").ToList();
        if (lines.Count == 0)
        {
            Say(skipped.Count == 0 ? "Everything is already set up that way." : $"There's nothing to change. Left out:\n{string.Join("\n", skipped)}", InfoBarSeverity.Informational);
            return false;
        }
        var text = new List<string>();
        foreach (var note in notes ?? []) text.Add("Note: " + (string?)note);
        text.AddRange(lines);
        if (skipped.Count > 0) text.Add("Left out:\n" + string.Join("\n", skipped));
        if (!await AskAsync($"{title} on {target.Name}?", string.Join("\n\n", text), $"Make {Count(lines.Count, "change")}")) return false;
        string? undo = null;
        if (!await RunAsync(async () => undo = (string?)(await _session.CallAsync("apply_batch", ("zone_id", target.Id), ("title", title), ("request", request.DeepClone()), ("fingerprint", (string)diff["fingerprint"]!)))!["history_id"])) return false;
        StopSelecting();
        await RunAsync(() => _session.LoadAsync(target));
        Say($"{Count(lines.Count, "change")} made on {target.Name}.", undoId: undo, undoZone: target);
        return true;
    }

    private static string Count(int n, string what) => $"{n} {what}{(n == 1 ? "" : "s")}";

    // ---- Several records ---------------------------------------------------------------

    private List<RecordRow> Selected => [.. List.SelectedItems.Cast<RecordRow>()];

    private void SelectClicked(object sender, RoutedEventArgs e)
    {
        if (List.SelectionMode == ListViewSelectionMode.Multiple)
        {
            StopSelecting();
            return;
        }
        List.SelectionMode = ListViewSelectionMode.Multiple;
        List.IsItemClickEnabled = false;
        SelectButton.Content = "Done";
        SelectionBar.Visibility = Visibility.Visible;
        ShowSelection();
    }

    private void StopSelecting()
    {
        List.SelectionMode = ListViewSelectionMode.None;
        List.IsItemClickEnabled = true;
        SelectButton.Content = "Select";
        SelectionBar.Visibility = Visibility.Collapsed;
    }

    private void SelectionChanged(object sender, SelectionChangedEventArgs e) => ShowSelection();

    private void ShowSelection()
    {
        var rows = Selected;
        Ui.Update(SelectedCount, $"{rows.Count} selected");
        var canProxy = rows.Count > 0 && rows.All(r => r.Type is "A" or "AAAA" or "CNAME");
        BulkDelete.IsEnabled = BulkTtl.IsEnabled = BulkCopy.IsEnabled = rows.Count > 0;
        BulkProxyOn.IsEnabled = BulkProxyOff.IsEnabled = canProxy;
    }

    private void SelectAllClicked(object sender, RoutedEventArgs e) => List.SelectAll();

    private async void BulkDeleteClicked(object sender, RoutedEventArgs e) =>
        await ReviewAsync(_zone, $"Delete {Count(Selected.Count, "record")}", new JsonObject { ["delete"] = new JsonArray([.. Selected.Select(r => (JsonNode)r.Id)]) });

    private async void BulkProxyOnClicked(object sender, RoutedEventArgs e) => await ChangeSelectedAsync("Turn the proxy on", new JsonObject { ["proxied"] = true });
    private async void BulkProxyOffClicked(object sender, RoutedEventArgs e) => await ChangeSelectedAsync("Turn the proxy off", new JsonObject { ["proxied"] = false });

    private async void BulkTtlClicked(object sender, RoutedEventArgs e)
    {
        var ttl = BulkTtls[int.Parse((string)((MenuFlyoutItem)sender).Tag)];
        await ChangeSelectedAsync($"Set TTL to {RecordRow.TtlText(ttl)}", new JsonObject { ["ttl"] = ttl });
    }

    private Task ChangeSelectedAsync(string title, JsonObject changes) =>
        ReviewAsync(_zone, title, new JsonObject { ["change"] = new JsonArray([.. Selected.Select(r => (JsonNode)new JsonObject { ["id"] = r.Id, ["changes"] = changes.DeepClone() })]) });

    private async void BulkCopyClicked(object sender, RoutedEventArgs e)
    {
        var rows = Selected;
        var targets = _session.Zones.Where(z => z != _zone && z.CanEdit).ToList();
        if (targets.Count == 0)
        {
            Say("There's no other domain in this account that you can edit.", InfoBarSeverity.Informational);
            return;
        }
        var target = new ComboBox { Header = "Copy to", ItemsSource = targets.Select(z => z.Name).ToList(), SelectedIndex = 0, HorizontalAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetAutomationId(target, "CopyTarget");
        var rewrite = new CheckBox { Content = Ui.Text($"Where a value points to a name in {_zone.Name}, point it to the same name in the other domain"), IsChecked = true };
        var panel = new StackPanel { Spacing = 12 };
        panel.Children.Add(target);
        panel.Children.Add(rewrite);
        var dialog = new ContentDialog { Title = $"Copy {Count(rows.Count, "record")}", Content = panel, PrimaryButtonText = "Review changes", CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Primary };
        if (await Ui.ShowAsync(dialog, XamlRoot) != ContentDialogResult.Primary) return;
        var zone = targets[target.SelectedIndex];
        JsonNode? request = null;
        if (await RunAsync(async () => request = await _session.CallAsync("copy_records", ("zone_id", _zone.Id), ("ids", new JsonArray([.. rows.Select(r => (JsonNode)r.Id)])), ("target_id", zone.Id), ("rewrite", rewrite.IsChecked == true))))
            await ReviewAsync(zone, $"Copy {Count(rows.Count, "record")} from {_zone.Name}", request!);
    }

    // ---- Email ---------------------------------------------------------------------------

    private async void EmailClicked(object sender, RoutedEventArgs e)
    {
        var dialog = new EmailSetupDialog(_session, _zone);
        await Ui.ShowAsync(dialog, XamlRoot);
        if (dialog.Setup is { } setup) await ReviewAsync(_zone, (string)setup["title"]!, setup["request"]!, setup["notes"] as JsonArray);
    }

    // ---- Changes made outside the app ------------------------------------------------------

    private void ShowOutside()
    {
        if (_zone.OutsideCount == 0)
        {
            OutsideBar.IsOpen = false;
            return;
        }
        var since = DateTimeOffset.FromUnixTimeMilliseconds(_zone.Outside.Min(o => (long)o["before"]!["since"]!)).LocalDateTime;
        var message = $"{Count(_zone.OutsideCount, "record")} changed outside this app since {since:g}. If that wasn't you or your team, check them now.";
        if (OutsideBar.IsOpen && OutsideBar.Message == message) return;
        Ui.Announce(OutsideBar, InfoBarSeverity.Warning, message);
    }

    private async void OutsideClicked(object sender, RoutedEventArgs e)
    {
        var lines = _zone.Outside.SelectMany(o => DiffLines(o["before"]!, _zone, "Added", "Changed", "Deleted"));
        var dialog = new ContentDialog
        {
            Title = $"Changed outside this app: {_zone.Name}",
            Content = new ScrollViewer { Content = Ui.Text(string.Join("\n\n", lines)), MaxHeight = 360 },
            PrimaryButtonText = "These are fine", SecondaryButtonText = "Open Restore", CloseButtonText = "Decide later", DefaultButton = ContentDialogButton.Close,
        };
        var answer = await Ui.ShowAsync(dialog, XamlRoot);
        if (answer == ContentDialogResult.Secondary) Tabs.SelectedItem = RestoreTab;
        if (answer != ContentDialogResult.Primary) return;
        await RunAsync(async () =>
        {
            await _session.CallAsync("mark_seen", ("zone_id", _zone.Id));
            await _session.LoadAsync(_zone);
        });
    }
}

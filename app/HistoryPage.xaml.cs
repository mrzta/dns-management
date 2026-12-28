using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DnsManagement;

public sealed partial class HistoryPage : Page
{
    private const int Shown = 200;
    private readonly Session _session = Session.Current!;

    public HistoryPage()
    {
        InitializeComponent();
        Loaded += async (_, _) =>
        {
            try { await ShowAsync(); }
            catch (Exception e) { Ui.Announce(Notice, InfoBarSeverity.Error, $"Couldn't open the history. ({e.Message})"); }
        };
    }

    private async Task ShowAsync()
    {
        var zones = _session.Zones.ToDictionary(z => z.Id);
        var entries = (await _session.CallAsync("history"))!.AsArray().Select(e => e!)
            .Where(e => (string)e["zone_id"]! is "" || zones.ContainsKey((string)e["zone_id"]!)).Take(Shown).ToList();
        Entries.Children.Clear();
        if (entries.Count == 0) Entries.Children.Add(Ui.Text("No changes yet."));
        foreach (var entry in entries) Entries.Children.Add((string?)entry["action"] == "request" ? RequestView(entry) : EntryView(entry, zones[(string)entry["zone_id"]!]));
    }

    private Border EntryView(JsonNode entry, Zone zone)
    {
        var action = (string)entry["action"]!;
        if (action == "restore") return RestoreView(entry, zone);
        if (action is "dnssec" or "setting") return OtherView(entry, zone, action);
        var state = (string?)entry["state"] ?? "unknown";
        var undone = (bool?)entry["undone"] == true;
        var record = action == "create" ? entry["after"] ?? entry["intended"] : entry["before"];
        var (glyph, verb) = action switch { "create" => ("\uE710", "Added"), "delete" => ("\uE74D", "Deleted"), _ => ("\uE70F", "Changed") };
        var row = record is null ? null : new RecordRow(record, zone);
        var title = row is null ? $"{verb} a record in {zone.Name}" : $"{verb} {row.Type} {row.FullName}";
        var time = DateTimeOffset.FromUnixTimeMilliseconds((long)entry["time"]!).LocalDateTime.ToString("g");
        var outcome = state switch
        {
            "failed" => $"Didn't work: {(string?)entry["error"]}",
            "done" when undone => "Undone",
            "done" when action == "update" => RecordRow.Changes(entry["changes"]),
            "done" => row?.Value ?? "",
            _ when undone => "Undone",
            _ => $"{(action == "update" ? RecordRow.Changes(entry["changes"]) : row?.Value)}\nCloudflare didn't reply, so this may or may not have worked. Undo checks first.",
        };
        var id = (string)entry["id"]!;
        return state != "failed" && !undone && zone.CanEdit
            ? Ui.Card(glyph, title, $"{time}\n{outcome}", Ui.Button("Undo", () => UndoAsync(id, zone)))
            : Ui.Card(glyph, title, $"{time}\n{outcome}");
    }

    /// <summary>A change made from the "All Cloudflare features" page.</summary>
    private Border RequestView(JsonNode entry)
    {
        var before = entry["before"]!;
        var time = DateTimeOffset.FromUnixTimeMilliseconds((long)entry["time"]!).LocalDateTime.ToString("g");
        var where = (string?)entry["zone"] is { Length: > 0 } zone ? $" for {zone}" : "";
        var outcome = (string?)entry["state"] == "done" ? "Done. This kind of change can't be undone automatically." + (before["previous"] is null ? " Earlier values weren't kept, because they could include secrets." : "") : $"Didn't finish: {(string?)entry["error"]}";
        UIElement[] actions = before["previous"] is { } previous
            ? [Ui.Button("Earlier values", () => Ui.TellAsync(XamlRoot, "Before this change", ExplorePage.Pretty(previous)))]
            : [];
        return Ui.Card("\uE71D", $"{(string?)before["title"]}{where}", $"{time}\n{outcome}", actions);
    }

    private Border RestoreView(JsonNode entry, Zone zone)
    {
        var time = DateTimeOffset.FromUnixTimeMilliseconds((long)entry["time"]!).LocalDateTime.ToString("g");
        var (undone, failed) = ((bool?)entry["undone"] == true, (string?)entry["state"] == "failed");
        var outcome = undone ? "Undone" : failed ? $"Didn't work, and nothing was changed: {(string?)entry["error"]}" : $"{entry["before"]?["count"]} records changed";
        return Ui.Card("\uE777", $"Restored {zone.Name}", $"{time}\n{outcome}",
            !undone && !failed && zone.CanEdit ? [Ui.Button("Undo", () => UndoAsync((string)entry["id"]!, zone))] : []);
    }

    private Border OtherView(JsonNode entry, Zone zone, string action)
    {
        var isSetting = action == "setting";
        var field = isSetting ? "value" : "status";
        var name = isSetting ? $"setting {((string?)entry["before"]?["id"])?.Replace('_', ' ')}" : "DNSSEC";
        var time = DateTimeOffset.FromUnixTimeMilliseconds((long)entry["time"]!).LocalDateTime.ToString("g");
        var undone = (bool?)entry["undone"] == true;
        var done = (string?)entry["state"] == "done";
        var outcome = undone ? "Undone" : done ? $"{entry["before"]?[field]}  \u2192  {entry["after"]?[field]}" : $"Didn't finish: {(string?)entry["error"]}";
        var id = (string)entry["id"]!;
        return Ui.Card(isSetting ? "\uE713" : "\uE72E", $"Changed {name} for {zone.Name}", $"{time}\n{outcome}", done && !undone && zone.CanEdit
            ? [Ui.Button("Undo", async () =>
            {
                if (!isSetting && !await Ui.ConfirmAsync(XamlRoot, $"Undo the DNSSEC change for {zone.Name}?", "If you added or removed the DS record where you bought the domain, put that back the way it was first. Otherwise your website and email may stop working.", "Undo")) return;
                await UndoAsync(id, zone);
            })] : []);
    }

    private async Task UndoAsync(string id, Zone zone)
    {
        try
        {
            await _session.CallAsync("undo", ("history_id", id));
            Ui.Announce(Notice, InfoBarSeverity.Success, "Undone.");
        }
        catch (CoreException e) { Ui.Announce(Notice, InfoBarSeverity.Error, e.Message); }
        await _session.LoadAsync(zone);
        await ShowAsync();
    }
}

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
        if (action is "restore" or "batch") return SeveralView(entry, zone);
        if (action == "outside") return OutsideView(entry, zone);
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
            ? Ui.Card(glyph, title, $"{time}\n{outcome}", Ui.Button("Undo", () => UndoAsync(id, zone), about: $"{title}, {time}"))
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
            ? [Ui.Button("Earlier values", () => Ui.TellAsync(XamlRoot, "Before this change", ExplorePage.Pretty(previous)), about: Label(entry))]
            : [];
        return Ui.Card("\uE71D", $"{(string?)before["title"]}{where}", $"{time}\n{outcome}", actions);
    }

    /// <summary>One line that says what happened, for lists.</summary>
    public static string Title(JsonNode entry)
    {
        var (action, zone, before) = ((string?)entry["action"], (string?)entry["zone"], entry["before"]);
        var record = action == "create" ? entry["after"] ?? entry["intended"] : before;
        var what = $"{(string?)record?["type"]} {(string?)record?["name"]}";
        var text = action switch
        {
            "create" => $"Added {what}",
            "delete" => $"Deleted {what}",
            "update" => $"Changed {what}",
            "batch" => $"{(string?)before?["title"]} on {zone}",
            "restore" => $"Restored {zone}",
            "dnssec" => $"Changed DNSSEC for {zone}",
            "setting" => $"Changed setting {((string?)before?["id"])?.Replace('_', ' ')} for {zone}",
            "outside" => $"{before?["count"]} changed outside this app on {zone}",
            _ => $"{(string?)before?["title"]}{(zone is { Length: > 0 } ? $" for {zone}" : "")}",
        };
        return (string?)entry["state"] == "failed" ? $"{text} (didn't work)" : (bool?)entry["undone"] == true ? $"{text} (undone)" : text;
    }

    private static string Label(JsonNode entry) => $"{Title(entry)}, {DateTimeOffset.FromUnixTimeMilliseconds((long)entry["time"]!).LocalDateTime:g}";

    private static string Lines(JsonNode? changes, Zone zone)
    {
        string Row(JsonNode? r) { var row = new RecordRow(r!, zone); return $"{row.Type} {row.Name}  {row.Value}"; }
        return string.Join("\n",
        [
            .. (changes?["remove"] as JsonArray ?? []).Select(r => $"Deleted  {Row(r)}"),
            .. (changes?["change"] as JsonArray ?? []).Select(c => $"Changed  {Row(c!["from"])}\n    {RecordRow.Changes(c["changes"]).Replace("\n", "\n    ")}"),
            .. (changes?["add"] as JsonArray ?? []).Select(r => $"Added  {Row(r)}"),
        ]);
    }

    private Border SeveralView(JsonNode entry, Zone zone)
    {
        var time = DateTimeOffset.FromUnixTimeMilliseconds((long)entry["time"]!).LocalDateTime.ToString("g");
        var (undone, failed) = ((bool?)entry["undone"] == true, (string?)entry["state"] == "failed");
        var before = entry["before"];
        var outcome = undone ? "Undone" : failed ? $"Didn't work, and nothing was changed: {(string?)entry["error"]}" : $"{before?["count"]} records changed together";
        List<UIElement> actions = [];
        if (before?["add"] is not null) actions.Add(Ui.Button("Details", () => Ui.TellAsync(XamlRoot, Title(entry), Lines(before, zone)), about: Label(entry)));
        if (!undone && !failed && zone.CanEdit && (string?)entry["action"] == "batch") actions.Add(Ui.Button("Undo", () => UndoAsync((string)entry["id"]!, zone), about: Label(entry)));
        return Ui.Card("\uE777", (string?)before?["title"] is { } title ? $"{title} on {zone.Name}" : $"Restored {zone.Name}", $"{time}\n{outcome}", [.. actions]);
    }

    private Border OutsideView(JsonNode entry, Zone zone)
    {
        var before = entry["before"]!;
        string When(JsonNode? time) => DateTimeOffset.FromUnixTimeMilliseconds((long)time!).LocalDateTime.ToString("g");
        return Ui.Card("\uE7BA", $"{before["count"]} changed outside this app on {zone.Name}", $"Between {When(before["since"])} and {When(entry["time"])}",
            Ui.Button("Details", () => Ui.TellAsync(XamlRoot, $"Changed outside this app: {zone.Name}", Lines(before, zone)), about: Label(entry)));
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
            }, about: Label(entry))] : []);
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

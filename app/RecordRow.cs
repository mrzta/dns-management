using System.Text.Json.Nodes;

namespace DnsManagement;

/// <summary>A DNS record as shown in lists.</summary>
public sealed partial class RecordRow(JsonNode json, Zone zone)
{
    public JsonNode Json { get; } = json;
    public Zone Zone { get; } = zone;
    public string Id => (string)Json["id"]!;
    public string Type => (string?)Json["type"] ?? "";
    public string FullName => (string?)Json["name"] ?? "";
    public string Name => ShortName(FullName, Zone.DnsName);
    public string Value => (Json["priority"] is { } p && Type == "MX" ? $"{p} " : "") + ((string?)Json["content"] ?? "");
    public string Ttl => TtlText((int?)Json["ttl"] ?? 1);
    public string Proxy => (bool?)Json["proxied"] == true ? "Proxied" : "DNS only";
    public string Comment => (string?)Json["comment"] ?? "";
    public bool CanEdit => Zone.CanEdit;
    // Screen readers list buttons on their own, so each one says what it belongs to.
    public string EditLabel => $"Edit {Type} {FullName}";
    public string DeleteLabel => $"Delete {Type} {FullName}";

    /// <summary>What screen readers announce for the row.</summary>
    private static readonly double TextScale = new Windows.UI.ViewManagement.UISettings().TextScaleFactor;
    /// <summary>A column that grows with the text size chosen in Windows.</summary>
    public static Microsoft.UI.Xaml.GridLength Column(double width) => new(width * (1 + (TextScale - 1) / 2));

    public override string ToString() => $"{Type} record, {FullName}, {Value}, {Proxy}";

    public static string ShortName(string name, string zone) =>
        name == zone ? "@" : name.EndsWith("." + zone, StringComparison.OrdinalIgnoreCase) ? name[..^(zone.Length + 1)] : name;

    /// <summary>One line for each difference the core found.</summary>
    public static string Changes(JsonNode? changes) =>
        string.Join("\n", (changes as JsonArray ?? []).Select(c => $"{c!["label"]}: {c["from"]}  \u2192  {c["to"]}"));

    public static string TtlText(int seconds) => seconds switch
    {
        1 => "Auto",
        < 60 => $"{seconds} sec",
        _ when seconds % 86400 == 0 => $"{seconds / 86400} day",
        _ when seconds % 3600 == 0 => $"{seconds / 3600} hr",
        _ when seconds % 60 == 0 => $"{seconds / 60} min",
        _ => $"{seconds} sec",
    };
}

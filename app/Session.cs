using System.Text.Json.Nodes;

namespace DnsManagement;

public sealed class Zone(JsonNode json)
{
    public string Id { get; } = (string)json["id"]!;
    public string Name { get; } = (string)json["name"]!;
    /// <summary>The name as DNS stores it, which differs for names such as zürich.example.</summary>
    public string DnsName { get; } = (string)json["dns_name"]!;
    public JsonNode Info { get; set; } = json;
    public List<JsonNode> Records { get; set; } = [];
    public List<JsonNode> Issues { get; set; } = [];
    public JsonNode? Dnssec { get; set; }
    public bool Loaded { get; set; }
    public string? Error { get; set; }
    public bool HasLocalCopy { get; set; } = true;
    public string AccountId => (string?)Info["account"]?["id"] ?? "";
    public string AccountName => (string?)Info["account"]?["name"] ?? AccountId;
    public bool CanEdit => (bool?)Info["can_edit"] ?? false;
    public int Warnings => Issues.Count(i => (string?)i["level"] == "warning");
}

/// <summary>One connected Cloudflare account (or the sample one) and everything loaded from it.</summary>
public sealed class Session
{
    private const int LoadAtOnce = 100; // the rest load slowly, to stay well inside Cloudflare's rate limit

    private ulong _id;

    public static Session? Current { get; private set; }
    public bool IsSample { get; private init; }
    public bool IsOffline { get; private init; }
    public bool KeySaved { get; set; } = true;
    public JsonNode Key { get; private set; } = new JsonObject();
    public List<Zone> Zones { get; private set; } = [];

    /// <summary>Raised on the UI thread each time a zone finishes loading.</summary>
    public event Action<Zone>? ZoneLoaded;

    /// <summary>Tests that ignore the saved key also stay away from the person's history and copies.</summary>
    public static string DataFolder { get; } = KeyStore.Ignored
        ? Path.Combine(Path.GetTempPath(), $"OpsDeskNs-test-{Environment.ProcessId}")
        : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "DnsManagement");

    public static async Task OpenAsync(string key, string? email) =>
        Current = await OpenAsync(new Session(), ("key", key), ("email", email), ("data_dir", DataFolder));

    public static async Task OpenSampleAsync()
    {
        var folder = Path.Combine(Path.GetTempPath(), $"DnsManagement-sample-{Environment.ProcessId}");
        if (Directory.Exists(folder)) Directory.Delete(folder, true);
        Current = await OpenAsync(new Session { IsSample = true }, ("mode", "sample"), ("data_dir", folder));
    }

    /// <summary>Shows the copies saved on this PC, view only.</summary>
    public static async Task OpenOfflineAsync() =>
        Current = await OpenAsync(new Session { IsOffline = true }, ("mode", "offline"), ("data_dir", DataFolder));

    public static bool HasOfflineCopy => File.Exists(Path.Combine(DataFolder, "copies", "overview.json"));

    public static void DeleteLocalData()
    {
        if (Directory.Exists(DataFolder)) Directory.Delete(DataFolder, true);
    }

    private static async Task<Session> OpenAsync(Session session, params (string, JsonNode?)[] args)
    {
        var reply = await Task.Run(() => Core.Call(0, "open", args));
        session._id = (ulong)reply!["session"]!;
        session.Key = reply["overview"]!["key"]!;
        session.Zones = [.. reply["overview"]!["zones"]!.AsArray().Select(z => new Zone(z!))];
        return session;
    }

    /// <summary>Every operation Cloudflare documents. Loaded once, when first needed.</summary>
    public static Task<List<JsonNode>> Catalog => _catalog.Value;
    private static readonly Lazy<Task<List<JsonNode>>> _catalog = new(() => Task.Run(() => Core.Call(0, "catalog")!.AsArray().Select(o => o!).ToList()));

    public void Close()
    {
        Core.Call(_id, "close");
        Current = null;
    }

    public Task<JsonNode?> CallAsync(string op, params (string, JsonNode?)[] args) => Task.Run(() => Core.Call(_id, op, args));

    public async Task LoadAsync(Zone zone)
    {
        try
        {
            var data = (await CallAsync("zone", ("zone_id", zone.Id)))!;
            zone.Info = data["zone"]!;
            zone.Records = [.. data["records"]!.AsArray().Select(r => r!)];
            zone.Issues = [.. data["issues"]!.AsArray().Select(i => i!)];
            zone.Dnssec = data["dnssec"];
            zone.HasLocalCopy = (bool?)data["local_copy"] ?? true;
            zone.Error = null;
            zone.Loaded = true;
        }
        catch (CoreException e) { zone.Error = e.Message; }
        ZoneLoaded?.Invoke(zone);
    }

    public async Task LoadAllAsync()
    {
        using var gate = new SemaphoreSlim(4);
        await Task.WhenAll(Zones.Take(LoadAtOnce).Select(async zone =>
        {
            await gate.WaitAsync();
            try { if (!zone.Loaded) await LoadAsync(zone); }
            finally { gate.Release(); }
        }));
        foreach (var zone in Zones.Skip(LoadAtOnce))
        {
            await Task.Delay(1000);
            if (Current != this) return;
            if (!zone.Loaded) await LoadAsync(zone);
        }
    }
}

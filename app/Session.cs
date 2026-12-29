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
    /// <summary>Changes made outside this app that nobody has confirmed yet.</summary>
    public List<JsonNode> Outside { get; set; } = [];
    public int OutsideCount => Outside.Sum(o => (int?)o["before"]?["count"] ?? 0);
    public JsonNode? Dnssec { get; set; }
    public bool Loaded { get; set; }
    public string? Error { get; set; }
    public bool HasLocalCopy { get; set; } = true;
    public string AccountId => (string?)Info["account"]?["id"] ?? "";
    public string AccountName => (string?)Info["account"]?["name"] ?? AccountId;
    public bool CanEdit => (bool?)Info["can_edit"] ?? false;
    public int Warnings => Issues.Count(i => (string?)i["level"] == "warning");
}

/// <summary>One connected key (or the sample account) and everything loaded with it.</summary>
public sealed class Session
{
    private const int LoadAtOnce = 100; // the rest load slowly, to stay well inside Cloudflare's rate limit

    private ulong _id;

    public static Session? Current { get; private set; }
    public bool IsSample { get; private init; }
    public bool IsOffline { get; private init; }
    public bool KeySaved { get; private set; } = true;
    /// <summary>The saved account this belongs to. Empty for the sample account.</summary>
    public Account? Account { get; set; }
    public JsonNode Key { get; private set; } = new JsonObject();
    public List<Zone> Zones { get; private set; } = [];

    /// <summary>Raised on the UI thread each time a zone finishes loading.</summary>
    public event Action<Zone>? ZoneLoaded;

    /// <summary>Tests that ignore the saved key also stay away from the person's history and copies.</summary>
    public static string DataFolder { get; } = KeyStore.Ignored
        ? Path.Combine(Path.GetTempPath(), $"OpsDeskNs-test-{Environment.ProcessId}")
        : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "DnsManagement");

    /// <summary>Opens a saved account. The one that was open stays open if this fails.</summary>
    public static async Task OpenAsync(Account account)
    {
        var session = await ConnectAsync(KeyStore.Key(account), account.Email, account.Folder);
        if (account.Name.Length == 0)
        {
            try { account = KeyStore.Rename(account, session.CloudflareName); }
            catch (Exception e) { ErrorLog.Write("naming the account", e); } // it still works without a name
        }
        Use(session, account);
    }

    /// <summary>Checks a new key, saves it and opens it. A key that is already saved is just opened.</summary>
    public static async Task AddAsync(string key, string? email)
    {
        if (KeyStore.Accounts().Find(a => KeyStore.Key(a) == key) is { } known)
        {
            await OpenAsync(known);
            return;
        }
        // Which folder it gets depends on whose account it is, so look first.
        var staging = Path.Combine(DataFolder, "accounts", "new-" + Guid.NewGuid().ToString("N"));
        var first = await ConnectAsync(key, email, staging);
        var id = KeyStore.IdFor(first.Zones.Select(z => z.AccountId), key);
        if (id == OriginalFolderId(key)) id = "";
        var name = first.CloudflareName;
        first.Disconnect();
        try { Directory.Delete(staging, true); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }

        Account account;
        var saved = true;
        try { account = KeyStore.Add(key, email, id, name); }
        catch (Exception e)
        {
            ErrorLog.Write("saving the key", e);
            (account, saved) = (new Account(id, name, email, ""), false);
        }
        var session = await ConnectAsync(key, email, account.Folder);
        session.KeySaved = saved;
        Use(session, account);
    }

    /// <summary>Whose data the original folder holds, for people who remove their first account and add it again.</summary>
    private static string? OriginalFolderId(string key)
    {
        try
        {
            return Core.Call(0, "copy_owners", ("data_dir", DataFolder)) is JsonArray owners ? KeyStore.IdFor(owners.Select(o => (string?)o ?? ""), key) : null;
        }
        catch (Exception) { return null; }
    }

    private static Task<Session> ConnectAsync(string key, string? email, string folder) =>
        // Lets the automated tests add accounts without a real key.
        KeyStore.Ignored && key.StartsWith("sample-", StringComparison.Ordinal)
            ? OpenAsync(new Session(), ("mode", "sample"), ("data_dir", folder))
            : OpenAsync(new Session(), ("key", key), ("email", email), ("data_dir", folder));

    private static void Use(Session session, Account? account)
    {
        var before = Current;
        session.Account = account;
        Current = session;
        before?.Disconnect();
        if (account is not null && session.KeySaved) KeyStore.Remember(account);
    }

    public static async Task OpenSampleAsync()
    {
        var folder = Path.Combine(Path.GetTempPath(), $"DnsManagement-sample-{Environment.ProcessId}");
        if (Directory.Exists(folder)) Directory.Delete(folder, true);
        Use(await OpenAsync(new Session { IsSample = true }, ("mode", "sample"), ("data_dir", folder)), null);
    }

    /// <summary>Shows the copies of this account saved on this PC, view only.</summary>
    public static async Task OpenOfflineAsync(Account account) =>
        Use(await OpenAsync(new Session { IsOffline = true }, ("mode", "offline"), ("data_dir", account.Folder)), account);

    public static bool HasOfflineCopy(Account account) => File.Exists(Path.Combine(account.Folder, "copies", "overview.dat"));

    /// <summary>Opens an account next to the current one, to look at it without switching. Close it afterwards.</summary>
    public static async Task<Session> PeekAsync(Account account, bool live)
    {
        var session = live ? await ConnectAsync(KeyStore.Key(account), account.Email, account.Folder)
            : await OpenAsync(new Session { IsOffline = true }, ("mode", "offline"), ("data_dir", account.Folder));
        session.Account = account;
        return session;
    }

    /// <summary>What Cloudflare calls the account behind this key.</summary>
    private string CloudflareName
    {
        get
        {
            var names = Zones.Select(z => z.AccountName).Where(n => n.Length > 0).Distinct().ToList();
            return names.Count switch { 0 => "Cloudflare account", 1 => names[0], _ => $"{names[0]} and {names.Count - 1} more" };
        }
    }

    /// <summary>Deletes this account's copies and history, and nothing of other accounts.</summary>
    public void DeleteLocalData()
    {
        var folder = Account?.Folder ?? DataFolder;
        var copies = Path.Combine(folder, "copies");
        if (Directory.Exists(copies)) Directory.Delete(copies, true);
        File.Delete(Path.Combine(folder, "history.dat"));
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
        Disconnect();
        if (Current == this) Current = null;
    }

    private void Disconnect() => Core.Call(_id, "close");

    public Task<JsonNode?> CallAsync(string op, params (string, JsonNode?)[] args) => Task.Run(() => Core.Call(_id, op, args));

    public async Task LoadAsync(Zone zone)
    {
        try { Fill(zone, (await CallAsync("zone", ("zone_id", zone.Id)))!); }
        catch (CoreException e) { zone.Error = e.Message; }
        ZoneLoaded?.Invoke(zone);
    }

    private static void Fill(Zone zone, JsonNode data)
    {
        zone.Info = data["zone"]!;
        zone.Records = [.. data["records"]!.AsArray().Select(r => r!)];
        zone.Issues = [.. data["issues"]!.AsArray().Select(i => i!)];
        zone.Outside = [.. (data["outside"] as JsonArray ?? []).Select(o => o!)];
        zone.Dnssec = data["dnssec"];
        zone.HasLocalCopy = (bool?)data["local_copy"] ?? true;
        zone.Error = null;
        zone.Loaded = true;
    }

    /// <summary>Looks for changes in the background. Stays silent, and leaves the screen alone, when there are none.</summary>
    private async Task CheckAsync(Zone zone)
    {
        try
        {
            var data = (await CallAsync("zone", ("zone_id", zone.Id)))!;
            var changed = !JsonNode.DeepEquals(data["records"], new JsonArray([.. zone.Records.Select(r => r.DeepClone())])) || !JsonNode.DeepEquals(data["dnssec"], zone.Dnssec) || (data["outside"] as JsonArray)?.Count != zone.Outside.Count;
            if (!changed && zone.Error is null) return;
            Fill(zone, data);
        }
        catch (CoreException) { return; } // tried again next time
        ZoneLoaded?.Invoke(zone);
    }

    public Task CheckAllAsync() => ForEachAsync(zone => zone.Loaded ? CheckAsync(zone) : LoadAsync(zone));

    private async Task ForEachAsync(Func<Zone, Task> work)
    {
        using var gate = new SemaphoreSlim(4);
        await Task.WhenAll(Zones.Take(LoadAtOnce).Select(async zone =>
        {
            await gate.WaitAsync();
            try { await work(zone); }
            finally { gate.Release(); }
        }));
    }

    public async Task LoadAllAsync()
    {
        await ForEachAsync(zone => zone.Loaded ? Task.CompletedTask : LoadAsync(zone));
        foreach (var zone in Zones.Skip(LoadAtOnce))
        {
            await Task.Delay(1000);
            if (Current != this) return;
            if (!zone.Loaded) await LoadAsync(zone);
        }
    }
}

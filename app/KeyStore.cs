using System.Security.Cryptography;
using System.Text;
using Windows.Security.Credentials;

namespace DnsManagement;

/// <summary>A saved Cloudflare key, with the name shown for it. The key itself stays in Credential Locker.</summary>
/// <param name="Id">Picks the folder for its history and copies. Empty for the first account, which keeps the original folder.</param>
/// <param name="Entry">How Credential Locker lists it.</param>
public sealed record Account(string Id, string Name, string? Email, string Entry)
{
    public string Label => Name.Length > 0 ? Name : Email ?? "My account";
    public string Folder => Id.Length == 0 ? Session.DataFolder : Path.Combine(Session.DataFolder, "accounts", Id);
}

/// <summary>Keeps each key in Windows Credential Locker, encrypted for this Windows user.</summary>
internal static class KeyStore
{
    private const string Resource = "DnsManagement.Cloudflare";
    private const string OldNoEmail = "token";
    private const string Format = "v2"; // v2|id|email|name, also read by core/src/mcp.rs

    /// <summary>For the automated tests: never read, replace or remove the person's own keys.</summary>
    public static readonly bool Ignored = Environment.GetCommandLineArgs().Contains("--ignore-saved-key");
    private static readonly Dictionary<string, string> TestKeys = [];

    private static string LastFile => Path.Combine(Session.DataFolder, "last-account.txt");

    public static List<Account> Accounts()
    {
        var entries = Ignored ? TestKeys.Keys.ToList() : new PasswordVault().RetrieveAll().Where(c => c.Resource == Resource).Select(c => c.UserName).ToList();
#if DEBUG
        // Development only: use cfkey.txt from the repo instead of saving a key.
        if (!Ignored && entries.Count == 0 && DevelopmentKey() is not null) entries.Add(OldNoEmail);
#endif
        return [.. entries.Select(Parse).OrderBy(a => a.Label, StringComparer.CurrentCultureIgnoreCase)];
    }

    public static string Key(Account account)
    {
        if (Ignored) return TestKeys[account.Entry];
#if DEBUG
        if (account.Entry == OldNoEmail && DevelopmentKey() is { } key) return key;
#endif
        var saved = new PasswordVault().Retrieve(Resource, account.Entry);
        saved.RetrievePassword();
        return saved.Password;
    }

    public static Account Add(string key, string? email, string id, string name, Account? replacing = null)
    {
        email = string.IsNullOrWhiteSpace(email) ? null : email.Trim();
        name = Unique(name.Trim(), replacing);
        var entry = string.Join('|', Format, id, Uri.EscapeDataString(email ?? ""), Uri.EscapeDataString(name));
        if (Ignored) TestKeys[entry] = key;
        else new PasswordVault().Add(new PasswordCredential(Resource, entry, key.Trim()));
        return Parse(entry);
    }

    public static Account Rename(Account account, string name)
    {
        if (name.Trim() == account.Name) return account;
        var renamed = Add(Key(account), account.Email, account.Id, name, account); // saved under the new name before the old one goes
        Remove(account);
        return renamed;
    }

    public static void Remove(Account account)
    {
        if (Ignored) { TestKeys.Remove(account.Entry); return; }
        var vault = new PasswordVault();
        vault.Remove(vault.Retrieve(Resource, account.Entry));
    }

    /// <summary>The account used most recently, or the first one.</summary>
    public static Account? Last(List<Account> accounts)
    {
        string? last = null;
        try { last = File.ReadAllText(LastFile); } catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return accounts.Find(a => last == Mark(a) || last == a.Entry) ?? accounts.FirstOrDefault(); // up to 1.3 it was the entry itself
    }

    public static void Remember(Account account)
    {
        try
        {
            Directory.CreateDirectory(Session.DataFolder);
            File.WriteAllText(LastFile, Mark(account));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { } // only a convenience
    }

    /// <summary>Recognises an account without writing its name or email to a file.</summary>
    private static string Mark(Account account) => Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(account.Entry)));

    /// <summary>The same Cloudflare account always gets the same id, so adding it again brings its history back.</summary>
    public static string IdFor(IEnumerable<string> cloudflareAccounts, string key)
    {
        var ids = cloudflareAccounts.Where(a => a.Length > 0).Distinct().Order(StringComparer.Ordinal).ToList();
        var source = ids.Count == 0 || Ignored ? key : string.Join(',', ids);
        return Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(source)))[..32];
    }

    private static Account Parse(string entry)
    {
        var parts = entry.Split('|');
        if (parts is not [Format, var id, var email, var name] || !id.All(char.IsAsciiHexDigit))
            return new("", "", entry == OldNoEmail ? null : entry, entry); // saved by version 1.3.3 or earlier
        return new(id, Uri.UnescapeDataString(name), email.Length == 0 ? null : Uri.UnescapeDataString(email), entry);
    }

    private static string Unique(string name, Account? replacing)
    {
        var taken = Accounts().Where(a => a != replacing).Select(a => a.Label).ToHashSet(StringComparer.CurrentCultureIgnoreCase);
        var result = name;
        for (var n = 2; taken.Contains(result); n++) result = $"{name} ({n})";
        return result;
    }

#if DEBUG
    private static string? DevelopmentKey()
    {
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
        {
            var file = Path.Combine(dir.FullName, "cfkey.txt");
            if (File.Exists(file)) return File.ReadAllText(file).Trim();
        }
        return null;
    }
#endif

    /// <summary>Same rule as the Rust core: only Global API Keys need an email.</summary>
    public static bool NeedsEmail(string key) =>
        key.StartsWith("cfk_", StringComparison.Ordinal) || (key.Length == 37 && key.All(char.IsAsciiHexDigit));
}

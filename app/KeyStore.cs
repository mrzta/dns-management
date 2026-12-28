using Windows.Security.Credentials;

namespace DnsManagement;

/// <summary>Keeps the key in Windows Credential Locker, encrypted for this Windows user.</summary>
internal static class KeyStore
{
    private const string Resource = "DnsManagement.Cloudflare";
    private const string NoEmail = "token";

    /// <summary>For the automated tests: never read, replace or remove the person's own key.</summary>
    private static readonly bool Ignored = Environment.GetCommandLineArgs().Contains("--ignore-saved-key");

    public static (string Key, string? Email)? Load()
    {
        if (Ignored) return null;
#if DEBUG
        // Development only: use cfkey.txt from the repo instead of saving a key.
        for (var dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
        {
            var file = Path.Combine(dir.FullName, "cfkey.txt");
            if (File.Exists(file)) return (File.ReadAllText(file).Trim(), null);
        }
#endif
        var saved = Find().FirstOrDefault();
        if (saved is null) return null;
        saved.RetrievePassword();
        return (saved.Password, saved.UserName == NoEmail ? null : saved.UserName);
    }

    public static void Save(string key, string? email)
    {
        if (Ignored) return;
        Clear();
        new PasswordVault().Add(new PasswordCredential(Resource, string.IsNullOrWhiteSpace(email) ? NoEmail : email.Trim(), key.Trim()));
    }

    public static void Clear()
    {
        if (Ignored) return;
        var vault = new PasswordVault();
        foreach (var credential in Find()) vault.Remove(credential);
    }

    private static IReadOnlyList<PasswordCredential> Find() =>
        new PasswordVault().RetrieveAll().Where(c => c.Resource == Resource).ToList();

    /// <summary>Same rule as the Rust core: only Global API Keys need an email.</summary>
    public static bool NeedsEmail(string key) =>
        key.StartsWith("cfk_", StringComparison.Ordinal) || (key.Length == 37 && key.All(char.IsAsciiHexDigit));
}

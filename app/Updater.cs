#if !STORE
using System.Diagnostics;
using System.Security.Cryptography;
using System.Text.Json.Nodes;

namespace DnsManagement;

internal sealed record Update(Version Version, Uri Download, string Sha256);

/// <summary>
/// Updates the GitHub version of the app. Left out of the Microsoft Store version, which the Store updates.
/// Only this project's own releases are accepted, and only if the file matches the fingerprint GitHub lists.
/// </summary>
internal static class Updater
{
    public const string ReleasePage = "https://github.com/mrzta/dns-management/releases/latest";
    private const string Installer = "OpsDeskNs-Setup-x64.exe";
#if UPDATE_TEST
    // Only in the copy that tools/test-update.ps1 builds. Release scripts check it never ships.
    private static readonly string Feed = "http://127.0.0.1:" + int.Parse(Environment.GetEnvironmentVariable("OPSDESK_NS_TEST_FEED_PORT")!) + "/release.json";
    private static readonly string Downloads = Feed[..^"release.json".Length];
#else
    private const string Feed = "https://api.github.com/repos/mrzta/dns-management/releases/latest";
    private const string Downloads = "https://github.com/mrzta/dns-management/releases/download/";
#endif

    private static readonly HttpClient Http = CreateClient();

    public static Version Current { get; } = Three(typeof(Updater).Assembly.GetName().Version!);

    /// <summary>The zip version has no uninstaller next to it, and can't replace itself.</summary>
    public static bool IsInstalled { get; } = File.Exists(Path.Combine(AppContext.BaseDirectory, "unins000.exe"));

    private static HttpClient CreateClient()
    {
        var client = new HttpClient { Timeout = TimeSpan.FromMinutes(15) };
        client.DefaultRequestHeaders.UserAgent.ParseAdd("OpsDeskNs");
        client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
        return client;
    }

    private static Version Three(Version v) => new(v.Major, v.Minor, Math.Max(v.Build, 0));

    /// <summary>Returns the newer version, or null when this one is current.</summary>
    public static async Task<Update?> CheckAsync()
    {
        using var limit = new CancellationTokenSource(TimeSpan.FromSeconds(20));
        var release = JsonNode.Parse(await Http.GetStringAsync(Feed, limit.Token))!;
        if (!Version.TryParse(((string?)release["tag_name"])?.TrimStart('v'), out var version) || Three(version) <= Current) return null;
        var asset = (release["assets"] as JsonArray ?? []).FirstOrDefault(a => (string?)a!["name"] == Installer);
        var url = (string?)asset?["browser_download_url"] ?? "";
        var digest = (string?)asset?["digest"] ?? "";
        if (!url.StartsWith(Downloads, StringComparison.Ordinal) || !digest.StartsWith("sha256:", StringComparison.Ordinal)) return null;
        return new Update(Three(version), new Uri(url), digest["sha256:".Length..]);
    }

    /// <summary>Downloads and checks the installer, then starts it. The app must close right after.</summary>
    public static async Task InstallAsync(Update update, IProgress<int> progress)
    {
        var folder = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(), "OpsDeskNs-update-" + Guid.NewGuid().ToString("N"))).FullName;
        var path = Path.Combine(folder, Installer);
        using (var reply = await Http.GetAsync(update.Download, HttpCompletionOption.ResponseHeadersRead))
        {
            reply.EnsureSuccessStatusCode();
            var total = reply.Content.Headers.ContentLength ?? 0;
            await using var from = await reply.Content.ReadAsStreamAsync();
            await using var to = File.Create(path);
            var buffer = new byte[1 << 16];
            long done = 0;
            for (int read; (read = await from.ReadAsync(buffer)) > 0;)
            {
                await to.WriteAsync(buffer.AsMemory(0, read));
                done += read;
                if (total > 0) progress.Report((int)(done * 100 / total));
            }
        }

        // Kept open while the installer starts, so nothing can swap the file after the check.
        await using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
        if (!Convert.ToHexString(await SHA256.HashDataAsync(file)).Equals(update.Sha256, StringComparison.OrdinalIgnoreCase))
        {
            await file.DisposeAsync();
            Directory.Delete(folder, true);
            throw new InvalidDataException("The download didn't match the fingerprint on GitHub, so it wasn't installed. Try again later.");
        }
        var start = new ProcessStartInfo(path) { UseShellExecute = true };
        foreach (var option in new[] { "/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/FORCECLOSEAPPLICATIONS", "/LaunchAfterUpdate=1" }) start.ArgumentList.Add(option);
        _ = Process.Start(start) ?? throw new InvalidOperationException("The installer didn't start.");
    }
}
#endif

using System.Text.Json.Nodes;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace DnsManagement;

/// <summary>A colour for each account, always shown together with its name, to avoid changing the wrong one.</summary>
internal static class AccountColours
{
    private static readonly (string Name, Color Colour)[] Palette =
    [
        ("Blue", Make(0x0F6CBD)), ("Green", Make(0x2E8B2E)), ("Purple", Make(0x8E6BC8)), ("Orange", Make(0xD9641A)),
        ("Teal", Make(0x0B8A8E)), ("Pink", Make(0xD0339A)), ("Red", Make(0xD13438)), ("Grey", Make(0x7A8A90)),
    ];

    public static List<string> Names { get; } = [.. Palette.Select(p => p.Name)];

    private static string FilePath => Path.Combine(Session.DataFolder, "account-colours.json");

    private static Color Make(int rgb) => Color.FromArgb(255, (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb);

    public static int IndexOf(Account account)
    {
        try
        {
            if ((int?)JsonNode.Parse(File.ReadAllText(FilePath))?[Key(account)] is { } chosen && chosen >= 0 && chosen < Palette.Length) return chosen;
        }
        catch (Exception) { } // nothing chosen yet
        return account.Id.Length == 0 ? 0 : Convert.ToInt32(account.Id[..4], 16) % Palette.Length;
    }

    public static SolidColorBrush BrushOf(Account account) => new(Palette[IndexOf(account)].Colour);

    public static void Choose(Account account, int index)
    {
        JsonObject all;
        try { all = JsonNode.Parse(File.ReadAllText(FilePath)) as JsonObject ?? []; } catch (Exception) { all = []; }
        all[Key(account)] = index;
        Directory.CreateDirectory(Session.DataFolder);
        File.WriteAllText(FilePath, all.ToJsonString());
    }

    private static string Key(Account account) => account.Id.Length == 0 ? "first" : account.Id;
}

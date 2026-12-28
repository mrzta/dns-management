using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace DnsManagement;

/// <summary>A row on the left: a group of features, or one operation in it.</summary>
public sealed partial record ExploreItem(string Title, string Detail, string? Group = null, JsonNode? Operation = null)
{
    public override string ToString() => $"{Title}, {Detail}";
}

public sealed partial class ExplorePage : Page
{
    private const int MostShown = 300;
    private const int LongestResult = 200_000;
    private static readonly JsonSerializerOptions Indented = new() { WriteIndented = true, Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private readonly Session _session = Session.Current!;
    private List<JsonNode> _operations = [];
    private string? _group;

    public ExplorePage()
    {
        InitializeComponent();
        Loaded += async (_, _) =>
        {
            _operations = await Session.Catalog;
            ShowItems();
        };
    }

    public static string Pretty(JsonNode? node) => node?.ToJsonString(Indented) ?? "Nothing";

    private static readonly string[] ScopeNames = ["For a domain", "For your account", "General"];

    private static int Scope(JsonNode operation) => (string)operation["path"]! switch
    {
        var p when p.StartsWith("/zones", StringComparison.Ordinal) => 0,
        var p when p.StartsWith("/accounts", StringComparison.Ordinal) => 1,
        _ => 2,
    };

    private static string Verb(JsonNode operation) => (string)operation["method"]! switch
    {
        "GET" => "View", "POST" => "Add or run", "DELETE" => "Delete", _ => "Change",
    };

    private void ShowItems()
    {
        var words = FindBox.Text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        bool Matches(JsonNode o) => words.All(w => $"{o["title"]} {o["group"]} {o["path"]}".Contains(w, StringComparison.OrdinalIgnoreCase));
        BackButton.Visibility = _group is null ? Visibility.Collapsed : Visibility.Visible;
        var found = _operations.Where(o => (_group is null || (string?)o["group"] == _group) && Matches(o));
        Items.ItemsSource = _group is null && words.Length == 0
            ? _operations.GroupBy(o => (string)o["group"]!).Select(g => (Group: g, Scope: g.Min(Scope)))
                .OrderBy(g => g.Scope).ThenBy(g => g.Group.Key, StringComparer.OrdinalIgnoreCase)
                .Select(g => new ExploreItem(Words(g.Group.Key), $"{ScopeNames[g.Scope]}, {g.Group.Count()} action{(g.Group.Count() == 1 ? "" : "s")}", Group: g.Group.Key)).ToList()
            : found.OrderByDescending(o => ((string)o["title"]!).Contains(FindBox.Text.Trim(), StringComparison.OrdinalIgnoreCase)).Take(MostShown).Select(o => new ExploreItem((string)o["title"]!, _group is null ? $"{Verb(o)}, {o["group"]}" : Verb(o), Operation: o)).ToList();
    }

    private void FindChanged(object sender, TextChangedEventArgs e) => ShowItems();

    private void BackClicked(object sender, RoutedEventArgs e)
    {
        _group = null;
        ShowItems();
    }

    private void ItemSelected(object sender, SelectionChangedEventArgs e)
    {
        if (Items.SelectedItem is not ExploreItem item) return;
        if (item.Operation is { } operation)
        {
            ShowForm(operation);
            return;
        }
        _group = item.Group;
        Form.Children.Clear();
        DispatcherQueue.TryEnqueue(ShowItems); // the list can't be replaced while it reports a selection
    }

    // ---- One operation ---------------------------------------------------------

    [GeneratedRegex(@"\{([^}]+)\}")]
    private static partial Regex Placeholders();

    private static string Words(string id) => char.ToUpperInvariant(id[0]) + id[1..].Replace('_', ' ');

    private void ShowForm(JsonNode operation)
    {
        Form.Children.Clear();
        var path = (string)operation["path"]!;
        var readOnly = (string)operation["method"]! == "GET";
        Form.Children.Add(Ui.Text((string)operation["title"]!, "SubtitleTextBlockStyle"));
        if ((string?)operation["help"] is { } help) Form.Children.Add(Ui.Text(help));
        if (operation["needs"] is JsonArray { Count: > 0 } needs) Form.Children.Add(Ui.Text($"Needs one of these permissions: {string.Join(", ", needs.Select(n => (string?)n))}"));
        if ((bool?)operation["upload"] == true)
        {
            Form.Children.Add(Ui.Text("This needs a file, which the app can't send yet. Use the Cloudflare website for it."));
            return;
        }

        var inputs = new Dictionary<string, Func<string>>();
        foreach (var name in Placeholders().Matches(path).Select(m => m.Groups[1].Value).Distinct())
        {
            if (path.StartsWith($"/zones/{{{name}}}", StringComparison.Ordinal)) inputs[name] = Choice("Domain", _session.Zones.Select(z => (z.Name, z.Id)));
            else if (path.StartsWith($"/accounts/{{{name}}}", StringComparison.Ordinal)) inputs[name] = Choice("Account", _session.Zones.Where(z => z.AccountId.Length > 0).Select(z => (z.AccountName, z.AccountId)).Distinct());
            else inputs[name] = Field(Form, "Param_", name, "");
        }

        var query = new Dictionary<string, Func<string>>();
        var options = new StackPanel { Spacing = 12 };
        foreach (var option in operation["query"] as JsonArray ?? [])
        {
            var name = (string)option!["name"]!;
            query[name] = Field((bool?)option["required"] == true ? Form : options, "Query_", name, (string?)option["help"] ?? "");
        }
        if (options.Children.Count > 0) Form.Children.Add(new Expander { Header = "More options", Content = options, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch });

        TextBox? body = null;
        if (operation.AsObject().ContainsKey("body"))
        {
            body = Code("Details to send (JSON). Replace the example values with your own.", Pretty(operation["body"]), editable: true);
            AutomationProperties.SetAutomationId(body, "RequestBody");
            Form.Children.Add(body);
        }

        var problem = new InfoBar { Severity = InfoBarSeverity.Error, IsClosable = false };
        var result = new StackPanel { Spacing = 8 };
        var run = Ui.Button(readOnly ? "View" : "Review", async () =>
        {
            problem.IsOpen = false;
            result.Children.Clear();
            try
            {
                var send = body is null || body.Text.Trim().Length == 0 ? null : JsonNode.Parse(body.Text);
                if (!readOnly && !await ReviewAsync(operation, inputs, body?.Text)) return;
                var reply = await _session.CallAsync("request", ("method", (string)operation["method"]!), ("path", path), ("params", Collect(inputs)), ("query", Collect(query)), ("body", send));
                Show(result, reply, readOnly);
            }
            catch (JsonException) { Fail("The details aren't valid JSON. Check for a missing quote, comma or bracket."); }
            catch (CoreException e) { Fail(e.Message); }

            void Fail(string message)
            {
                Ui.Announce(problem, InfoBarSeverity.Error, message);
            }
        }, accent: true);
        AutomationProperties.SetAutomationId(run, "RunButton");
        Form.Children.Add(run);
        Form.Children.Add(problem);
        Form.Children.Add(result);
    }

    private static JsonObject Collect(Dictionary<string, Func<string>> fields)
    {
        var values = new JsonObject();
        foreach (var (name, read) in fields) values[name] = read();
        return values;
    }

    private Func<string> Choice(string header, IEnumerable<(string Name, string Id)> choices)
    {
        var all = choices.ToList();
        var box = new ComboBox { Header = header, ItemsSource = all.Select(c => c.Name).ToList(), SelectedIndex = all.Count > 0 ? 0 : -1, MinWidth = 280 };
        Form.Children.Add(box);
        return () => box.SelectedIndex >= 0 ? all[box.SelectedIndex].Id : "";
    }

    private static Func<string> Field(StackPanel parent, string prefix, string name, string help)
    {
        var box = new TextBox { Header = Words(name), PlaceholderText = help };
        AutomationProperties.SetAutomationId(box, prefix + name);
        parent.Children.Add(box);
        return () => box.Text;
    }

    private static TextBox Code(string header, string text, bool editable)
    {
        var box = CodeBox(text, editable);
        box.Header = new TextBlock { Text = header, FontFamily = FontFamily.XamlAutoFontFamily, TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetName(box, header);
        return box;
    }

    private static TextBox CodeBox(string text, bool editable) => new()
    {
        AcceptsReturn = true, Text = text, IsReadOnly = !editable, IsSpellCheckEnabled = false,
        FontFamily = new FontFamily("Consolas"), MinHeight = 120, MaxHeight = 420, TextWrapping = TextWrapping.Wrap,
    };

    private async Task<bool> ReviewAsync(JsonNode operation, Dictionary<string, Func<string>> inputs, string? body)
    {
        var path = (string)operation["path"]!;
        var where = path.StartsWith("/zones/{", StringComparison.Ordinal) && _session.Zones.Find(z => inputs.Values.Any(v => v() == z.Id)) is { } zone ? $"Domain: {zone.Name}\n" : "";
        var others = string.Concat(inputs.Where(i => _session.Zones.All(z => z.Id != i.Value() && z.AccountId != i.Value())).Select(i => $"{Words(i.Key)}: {i.Value()}\n"));
        var acknowledge = Regex.IsMatch(path, "subscription|registrar|billing|purchase") ? "I understand this may cost money or change what I pay Cloudflare."
            : (string)operation["method"]! == "DELETE" ? "I understand this can't be undone automatically." : null;
        return await Ui.ConfirmAsync(XamlRoot, (string)operation["title"]! + "?", $"{where}{others}\n{body}\n\nThis changes your live Cloudflare account, and some features cost extra.", Verb(operation) == "Delete" ? "Delete" : "Make this change", acknowledge);
    }

    private static void Show(StackPanel panel, JsonNode? reply, bool readOnly)
    {
        var result = reply?["result"];
        var summary = result switch
        {
            JsonArray { Count: 0 } => "Nothing set up yet.",
            JsonArray items => $"{reply!["result_info"]?["total_count"] ?? items.Count} found.",
            _ => readOnly ? "Loaded." : "Done.",
        };
        panel.Children.Add(Ui.Text(summary, "BodyStrongTextBlockStyle"));
        if (result is null or JsonArray { Count: 0 }) return;
        var text = Pretty(result);
        var box = Code("Result", text.Length > LongestResult ? text[..LongestResult] + "\n... shortened" : text, editable: false);
        AutomationProperties.SetAutomationId(box, "ResultBox");
        panel.Children.Add(box);
    }
}

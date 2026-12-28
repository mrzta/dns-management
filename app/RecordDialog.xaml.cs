using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DnsManagement;

public sealed partial class RecordDialog : ContentDialog
{
    private sealed record Kind(string Help, string Value, string Example);

    private static readonly Dictionary<string, Kind> Kinds = new()
    {
        ["A"] = new("Points a name to a server's IPv4 address.", "IPv4 address", "192.0.2.1"),
        ["AAAA"] = new("Points a name to a server's IPv6 address.", "IPv6 address", "2001:db8::1"),
        ["CNAME"] = new("Makes a name an alias of another name.", "Target name", "host.example.com"),
        ["MX"] = new("Says which server receives email.", "Mail server", "mail.example.com"),
        ["TXT"] = new("Holds text, often to prove ownership or protect email.", "Text", "v=spf1 -all"),
        ["NS"] = new("Hands a subdomain to other nameservers.", "Nameserver", "ns1.example.com"),
        ["CAA"] = new("Limits who may issue certificates for this domain.", "", ""),
        ["SRV"] = new("Tells apps where to find a service, such as _sip._tcp.", "", ""),
    };

    /// <summary>Types made of several fields. The default's kind decides how input is read.</summary>
    private static readonly Dictionary<string, Func<JsonObject>> Structured = new()
    {
        ["CAA"] = () => new() { ["flags"] = 0, ["tag"] = "issue", ["value"] = "" },
        ["SRV"] = () => new() { ["priority"] = 10, ["weight"] = 5, ["port"] = 443, ["target"] = "" },
    };

    private readonly Session _session;
    private readonly Zone _zone;
    private readonly JsonNode? _record;
    private readonly bool _isNew;
    private readonly List<int> _ttls = [1, 60, 300, 3600, 86400];
    private readonly Dictionary<string, (TextBox Box, bool IsNumber)> _data = [];

    /// <summary>Set once the record was saved, for Undo.</summary>
    public string? HistoryId { get; private set; }

    /// <param name="record">The record to edit, or values to start a new one with.</param>
    public RecordDialog(Session session, Zone zone, JsonNode? record, bool isNew)
    {
        InitializeComponent();
        (_session, _zone, _record, _isNew) = (session, zone, record, isNew);
        Title = isNew ? "Add record" : "Edit record";
        var type = (string?)record?["type"] ?? "A";
        TypeBox.ItemsSource = Kinds.ContainsKey(type) ? Kinds.Keys.ToList() : [.. Kinds.Keys, type];
        TypeBox.IsEnabled = isNew;
        NameBox.Text = record is null ? "" : RecordRow.ShortName((string)record["name"]!, zone.DnsName);
        ValueBox.Text = (string?)record?["content"] ?? "";
        CommentBox.Text = (string?)record?["comment"] ?? "";
        ProxyToggle.IsOn = (bool?)record?["proxied"] ?? false;
        if (record?["priority"] is { } priority) PriorityBox.Value = (double)priority;
        var ttl = (int?)record?["ttl"] ?? 1;
        if (!_ttls.Contains(ttl)) _ttls.Add(ttl);
        TtlBox.ItemsSource = _ttls.Select(t => t == 1 ? "Automatic (recommended)" : RecordRow.TtlText(t)).ToList();
        TtlBox.SelectedIndex = _ttls.IndexOf(ttl);
        TypeBox.SelectedItem = type;
        ShowName();
    }

    private string Type => (string)TypeBox.SelectedItem;
    private bool CanProxy => Type is "A" or "AAAA" or "CNAME";

    private void TypeChanged(object sender, SelectionChangedEventArgs e)
    {
        var kind = Kinds.GetValueOrDefault(Type) ?? new("", "Value", "");
        TypeHelp.Text = kind.Help;
        TypeHelp.Visibility = Visible(kind.Help.Length > 0);
        ValueBox.Header = kind.Value;
        ValueBox.PlaceholderText = kind.Example;
        PriorityBox.Visibility = Visible(Type == "MX");
        ProxyToggle.Visibility = Visible(CanProxy);

        _data.Clear();
        DataFields.Children.Clear();
        var fields = _record?["data"] as JsonObject ?? Structured.GetValueOrDefault(Type)?.Invoke();
        ValueBox.Visibility = Visible(fields is null);
        foreach (var (name, value) in fields ?? [])
        {
            var box = new TextBox { Header = char.ToUpperInvariant(name[0]) + name[1..].Replace('_', ' '), Text = value?.ToString() ?? "" };
            _data[name] = (box, value?.GetValueKind() == System.Text.Json.JsonValueKind.Number);
            AutomationProperties.SetAutomationId(box, "Data_" + name);
            DataFields.Children.Add(box);
        }
    }

    private static Visibility Visible(bool yes) => yes ? Visibility.Visible : Visibility.Collapsed;

    private void NameChanged(object sender, TextChangedEventArgs e) => ShowName();

    private void ShowName()
    {
        // Until the name is edited, keep exactly what the record has, however odd it looks.
        if (_record is not null && NameBox.Text == RecordRow.ShortName((string)_record["name"]!, _zone.DnsName))
        {
            NamePreview.Text = (string)_record["name"]!;
            return;
        }
        var name = NameBox.Text.Trim().TrimEnd('.');
        bool Is(string zone) => name.Equals(zone, StringComparison.OrdinalIgnoreCase);
        bool Ends(string zone) => name.EndsWith("." + zone, StringComparison.OrdinalIgnoreCase);
        NamePreview.Text = name is "" or "@" || Is(_zone.Name) || Is(_zone.DnsName) ? _zone.Name
            : Ends(_zone.Name) || Ends(_zone.DnsName) ? name : $"{name}.{_zone.Name}";
    }

    private JsonObject Read()
    {
        var record = new JsonObject
        {
            ["type"] = Type,
            ["name"] = NamePreview.Text,
            ["ttl"] = _ttls[TtlBox.SelectedIndex],
            ["comment"] = CommentBox.Text.Trim(),
        };
        if (CanProxy) record["proxied"] = ProxyToggle.IsOn;
        if (Type == "MX") record["priority"] = double.IsNaN(PriorityBox.Value) ? null : (int)PriorityBox.Value;
        if (_data.Count == 0)
        {
            record["content"] = ValueBox.Text;
            return record;
        }
        var data = new JsonObject();
        foreach (var (name, (box, isNumber)) in _data)
        {
            if (box.Text.Trim().Length == 0) throw new CoreException("Invalid", $"Fill in \"{box.Header}\".");
            if (!isNumber) data[name] = box.Text.Trim();
            else if (long.TryParse(box.Text.Trim(), out var number)) data[name] = number;
            else throw new CoreException("Invalid", $"\"{box.Header}\" must be a number.");
        }
        record["data"] = data;
        return record;
    }

    private async void SaveClicked(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        var deferral = args.GetDeferral();
        IsPrimaryButtonEnabled = false;
        try
        {
            var record = Read();
            var reply = _isNew
                ? await _session.CallAsync("create_record", ("zone_id", _zone.Id), ("record", record))
                : await _session.CallAsync("update_record", ("zone_id", _zone.Id), ("record_id", (string)_record!["id"]!), ("record", record), ("seen", (string?)_record["modified_on"]));
            HistoryId = (string?)reply!["history_id"];
        }
        catch (Exception e)
        {
            Ui.Announce(Problem, InfoBarSeverity.Error, e.Message);
            args.Cancel = true; // keep what they typed
        }
        finally
        {
            IsPrimaryButtonEnabled = true;
            deferral.Complete();
        }
    }
}

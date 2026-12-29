using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace DnsManagement;

/// <summary>Asks what a ready-made email setup needs. Nothing changes until the result is reviewed.</summary>
internal sealed partial class EmailSetupDialog : ContentDialog
{
    private readonly Session _session;
    private readonly Zone _zone;
    private readonly ComboBox _service = new() { Header = "Email service", ItemsSource = new[] { "Google Workspace", "Microsoft 365" }, HorizontalAlignment = HorizontalAlignment.Stretch };
    private readonly StackPanel _fields = new() { Spacing = 12 };
    private readonly InfoBar _problem = new() { IsClosable = false };
    private readonly Dictionary<string, TextBox> _values = [];

    /// <summary>The changes to review, once everything was filled in.</summary>
    public JsonNode? Setup { get; private set; }

    public EmailSetupDialog(Session session, Zone zone)
    {
        (_session, _zone) = (session, zone);
        Title = "Set up email";
        PrimaryButtonText = "Review changes";
        CloseButtonText = "Cancel";
        DefaultButton = ContentDialogButton.Primary;
        AutomationProperties.SetAutomationId(_service, "EmailService");
        _service.SelectionChanged += (_, _) => ShowFields();
        var panel = new StackPanel { Spacing = 12, Width = 440, Padding = new Thickness(3, 0, 16, 0) };
        panel.Children.Add(_problem);
        panel.Children.Add(Ui.Text($"Adds the records that let your email service handle mail for {zone.Name}. You'll see every change before anything happens."));
        panel.Children.Add(_service);
        panel.Children.Add(_fields);
        Content = new ScrollViewer { Content = panel };
        _service.SelectedIndex = 0;
        PrimaryButtonClick += ReviewClicked;
    }

    private bool Google => _service.SelectedIndex == 0;

    private void ShowFields()
    {
        _fields.Children.Clear();
        _values.Clear();
        _problem.IsOpen = false;
        if (Google)
        {
            Add("dkim", "DKIM key (optional)", "v=DKIM1; k=rsa; p=...", "Google Admin console: Apps, Google Workspace, Gmail, Authenticate email.");
            Add("verification", "Verification code (optional)", "google-site-verification=...", "Only needed if Google is still asking you to prove you own the domain.");
        }
        else
        {
            Add("mx", "MX address", "example-com.mail.protection.outlook.com", "Microsoft 365 admin center: Settings, Domains, your domain, DNS records.");
            Add("dkim1", "DKIM address for selector1 (optional)", "selector1-example-com._domainkey...", "Microsoft Defender portal: Email authentication settings, DKIM.");
            Add("dkim2", "DKIM address for selector2 (optional)", "selector2-example-com._domainkey...", "");
            Add("verification", "Verification code (optional)", "MS=ms12345678", "Only needed if Microsoft is still asking you to prove you own the domain.");
        }

        void Add(string name, string header, string example, string where)
        {
            var box = new TextBox { Header = header, PlaceholderText = example, TextWrapping = TextWrapping.Wrap };
            AutomationProperties.SetAutomationId(box, "Email_" + name);
            if (where.Length > 0) AutomationProperties.SetHelpText(box, where);
            _values[name] = box;
            _fields.Children.Add(box);
            if (where.Length > 0) _fields.Children.Add(Ui.Text(where));
        }
    }

    private async void ReviewClicked(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        var deferral = args.GetDeferral();
        IsPrimaryButtonEnabled = false;
        try
        {
            var values = new JsonObject();
            foreach (var (name, box) in _values) values[name] = box.Text;
            Setup = await _session.CallAsync("email_setup", ("zone_id", _zone.Id), ("provider", Google ? "google" : "microsoft"), ("values", values));
        }
        catch (Exception e)
        {
            if (e is not CoreException) ErrorLog.Write("email setup", e);
            Ui.Announce(_problem, InfoBarSeverity.Error, e.Message);
            args.Cancel = true; // keep what they typed
        }
        finally
        {
            IsPrimaryButtonEnabled = true;
            deferral.Complete();
        }
    }
}

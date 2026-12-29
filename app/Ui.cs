using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Shapes;

namespace DnsManagement;

internal static class Ui
{
    public static Style Style(string key) => (Style)Application.Current.Resources[key];

    public static TextBlock Text(string text, string style = "Quiet") =>
        new() { Text = text, Style = Style(style), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };

    public static TextBlock Heading(string text)
    {
        var block = Text(text, "SubtitleTextBlockStyle");
        AutomationProperties.SetHeadingLevel(block, AutomationHeadingLevel.Level2);
        return block;
    }

    /// <param name="about">What the button belongs to, for screen readers, when a page has several with the same text.</param>
    public static Button Button(string text, Func<Task> onClick, bool accent = false, string? about = null)
    {
        var button = new Button { Content = text };
        if (about is not null) AutomationProperties.SetName(button, $"{text}: {about}");
        if (accent) button.Style = Style("AccentButtonStyle");
        button.Click += async (_, _) =>
        {
            button.IsEnabled = false;
            try { await onClick(); }
            catch (Exception e) { ErrorLog.Write($"button {text}", e); await TellAsync(button.XamlRoot, "That didn't work", e.Message); }
            finally { button.IsEnabled = true; }
        };
        return button;
    }

    /// <summary>A card with an icon, a title, an explanation and optional controls on the right.</summary>
    public static Border Card(string glyph, string title, string detail, params UIElement[] actions)
    {
        var grid = new Grid { ColumnSpacing = 16 };
        grid.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new() { Width = new(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        grid.Children.Add(new FontIcon { Glyph = glyph, FontSize = 20, VerticalAlignment = VerticalAlignment.Center });
        var text = new StackPanel { Spacing = 2, VerticalAlignment = VerticalAlignment.Center };
        text.Children.Add(Text(title, "BodyStrongTextBlockStyle"));
        if (detail.Length > 0) text.Children.Add(Text(detail));
        Grid.SetColumn(text, 1);
        grid.Children.Add(text);
        var right = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8, VerticalAlignment = VerticalAlignment.Center };
        foreach (var action in actions) right.Children.Add(action);
        Grid.SetColumn(right, 2);
        grid.Children.Add(right);
        return new Border { Style = Style("Card"), Child = grid };
    }

    private static bool _dialogOpen;

    /// <summary>Windows allows one dialog at a time in the whole app, so extra ones are ignored.</summary>
    public static async Task<ContentDialogResult?> ShowAsync(ContentDialog dialog, XamlRoot? root)
    {
        if (_dialogOpen || root is null) return null;
        _dialogOpen = true;
        try
        {
            dialog.XamlRoot = root;
            NameAccount(dialog);
            return await dialog.ShowAsync();
        }
        finally { _dialogOpen = false; }
    }

    /// <summary>Puts the account's name and colour at the top of every question, so nobody changes the wrong one.</summary>
    private static void NameAccount(ContentDialog dialog)
    {
        if (Session.Current?.Account is not { } account || dialog.Title is not string title) return;
        var chip = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        chip.Children.Add(new Ellipse { Width = 10, Height = 10, Fill = AccountColours.BrushOf(account), VerticalAlignment = VerticalAlignment.Center });
        chip.Children.Add(new TextBlock { Text = account.Label, Style = Style("Quiet"), FontSize = 14, TextTrimming = TextTrimming.CharacterEllipsis });
        var panel = new StackPanel { Spacing = 4 };
        panel.Children.Add(chip);
        panel.Children.Add(new TextBlock { Text = title, TextWrapping = TextWrapping.Wrap });
        dialog.Title = panel;
        AutomationProperties.SetName(dialog, $"{title} Account: {account.Label}");
    }

    public static async Task TellAsync(XamlRoot? root, string title, string message) =>
        await ShowAsync(new ContentDialog { Title = title, Content = new ScrollViewer { Content = Text(message), MaxHeight = 420 }, CloseButtonText = "Close" }, root);

    /// <summary>Reopening makes screen readers announce the new message.</summary>
    public static void Announce(InfoBar bar, InfoBarSeverity severity, string message)
    {
        bar.IsOpen = false;
        (bar.Severity, bar.Message) = (severity, message);
        bar.IsOpen = true;
    }

    /// <summary>Changes a text that screen readers should read out when it changes.</summary>
    public static void Update(TextBlock block, string text)
    {
        if (block.Text == text) return;
        block.Text = text;
        (FrameworkElementAutomationPeer.FromElement(block) ?? FrameworkElementAutomationPeer.CreatePeerForElement(block))?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
    }

    /// <summary>Asks before something risky. Cancel is always the default.</summary>
    public static async Task<bool> ConfirmAsync(XamlRoot? root, string title, string message, string yes, string? acknowledge = null)
    {
        var dialog = new ContentDialog
        {
            Title = title, Content = new ScrollViewer { Content = Text(message), MaxHeight = 360 }, PrimaryButtonText = yes,
            CloseButtonText = "Cancel", DefaultButton = ContentDialogButton.Close,
        };
        if (acknowledge is not null)
        {
            var check = new CheckBox { Content = Text(acknowledge) };
            check.Checked += (_, _) => dialog.IsPrimaryButtonEnabled = true;
            check.Unchecked += (_, _) => dialog.IsPrimaryButtonEnabled = false;
            dialog.IsPrimaryButtonEnabled = false;
            var panel = new StackPanel { Spacing = 12 };
            var body = (UIElement)dialog.Content;
            dialog.Content = null;
            panel.Children.Add(body);
            panel.Children.Add(check);
            dialog.Content = panel;
        }
        return await ShowAsync(dialog, root) == ContentDialogResult.Primary;
    }
}

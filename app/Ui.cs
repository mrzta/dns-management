using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace DnsManagement;

internal static class Ui
{
    public static Style Style(string key) => (Style)Application.Current.Resources[key];

    public static TextBlock Text(string text, string style = "Quiet") =>
        new() { Text = text, Style = Style(style), TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };

    public static Button Button(string text, Func<Task> onClick, bool accent = false)
    {
        var button = new Button { Content = text };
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
            return await dialog.ShowAsync();
        }
        finally { _dialogOpen = false; }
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

using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace FluxScale;

public sealed partial class MainWindow
{
    private readonly HashSet<Grid> helpRows = new();

    private void HelpRowLoaded(object sender, RoutedEventArgs args)
    {
        var row = (Grid)sender;
        if (row.Children.Count > 0 && row.Children[0] is FrameworkElement field && field.Visibility == Visibility.Collapsed)
            row.Visibility = Visibility.Collapsed;
        if (helpRows.Add(row)) TranslateHelp(row);
    }

    private static void TranslateHelp(Grid row)
    {
        var field = (FrameworkElement)row.Children[0];
        var text = T("help" + field.Name);
        AutomationProperties.SetHelpText(field, text);
        // The transparent row remains hoverable when the setting is disabled.
        ToolTipService.SetToolTip(row, new TextBlock
        {
            Text = text, MaxWidth = 300, TextWrapping = TextWrapping.Wrap
        });
    }
}

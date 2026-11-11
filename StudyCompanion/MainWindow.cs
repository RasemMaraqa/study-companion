using System.Globalization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace StudyCompanion;

internal sealed partial class MainWindow : Window
{
    private static readonly Brush Paper = Paint("#F7F6F0");
    private static readonly Brush White = Paint("#FFFFFF");
    private static readonly Brush Ink = Paint("#252920");
    private static readonly Brush Muted = Paint("#606459");
    private static readonly Brush Line = Paint("#E3E1D7");
    private static readonly Brush Sidebar = Paint("#202820");
    private static readonly Brush SidebarText = Paint("#CFD4C5");
    private static readonly Brush SidebarActive = Paint("#394537");
    private static readonly Brush Green = Paint("#2E624A");
    private static readonly Brush PaleGreen = Paint("#E5EEE3");
    private static readonly Brush Orange = Paint("#F6B581");
    private static readonly Brush Rust = Paint("#983F2D");
    private static readonly Brush PaleOrange = Paint("#FBE9DB");
    private static readonly Brush[] PillarColors =
    [
        Paint("#428266"), Paint("#B75940"), Paint("#5E73A9"), Paint("#8B5A91"),
        Paint("#A47727"), Paint("#3C818C"), Paint("#A14F74"), Paint("#68743D")
    ];

    private static readonly (string Name, string Icon)[] Destinations =
    [
        ("Dashboard", "\uE80F"), ("Activity", "\uE823"), ("Workspace", "\uE8B7"),
        ("Roadmap", "\uE707"), ("Settings", "\uE713")
    ];

    private readonly StudyStore store;
    private StudyData Data => store.Data;
    private readonly DispatcherTimer timer;
    private readonly ScrollViewer pageScroll = new()
    {
        VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
        HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
        Focusable = false
    };
    private readonly TextBlock sectionTitle = Text("", 13, Muted, FontWeights.SemiBold);
    private readonly TextBlock localDate = Text("", 13, Muted);
    private readonly TextBlock railStatus = Text("Ready when you are", 12, SidebarText);
    private readonly Button railFocus;
    private readonly Dictionary<string, Button> navButtons = [];
    private readonly Border notice;
    private readonly TextBlock noticeText = Text("", 13, Green, FontWeights.SemiBold);
    private string currentPage = "Dashboard";
    private Guid? workspacePillar;
    private Guid? roadmapPillar;
    private Guid? focusPillar;
    private Guid? focusTask;
    private Guid? focusResource;
    private DateOnly renderedDay = StudyCalendar.Today;

    public MainWindow(StudyStore store)
    {
        this.store = store;
        Title = "Study Companion";
        Icon = BitmapFrame.Create(new Uri("pack://application:,,,/StudyCompanion.ico"));
        Width = 1240;
        Height = 885;
        MinWidth = 865;
        MinHeight = 560;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        Background = Paper;
        UseLayoutRounding = true;

        var root = new Grid();
        root.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(218) });
        root.ColumnDefinitions.Add(new ColumnDefinition());
        Content = root;

        var rail = new DockPanel { Background = Sidebar, LastChildFill = true };
        var mark = new Border { Background = Orange, CornerRadius = new CornerRadius(11), Width = 44, Height = 44,
            Child = Glyph("\uE736", 22, Sidebar) };
        var brand = Horizontal(mark, Vertical(Text("Study", 22, White, FontWeights.Bold), Text("Companion", 13, SidebarText)));
        brand.Margin = new Thickness(21, 29, 17, 34);
        DockPanel.SetDock(brand, Dock.Top);
        rail.Children.Add(brand);

        var nav = Vertical(Overline("LEARNING SPACE", SidebarText));
        ((FrameworkElement)nav.Children[0]).Margin = new Thickness(10, 0, 0, 9);
        nav.Margin = new Thickness(13, 0, 13, 0);
        foreach (var (name, symbol) in Destinations)
        {
            var button = Button(name, () => ShowPage(name));
            button.Content = Horizontal(Glyph(symbol, 16, SidebarText), Text(name, 14, White, FontWeights.SemiBold));
            button.HorizontalContentAlignment = HorizontalAlignment.Left;
            button.Padding = new Thickness(11, 9, 8, 9);
            button.Height = 43;
            button.Margin = new Thickness(0, 0, 0, 4);
            button.BorderBrush = Brushes.Transparent;
            navButtons.Add(name, button);
            nav.Children.Add(button);
        }
        DockPanel.SetDock(nav, Dock.Top);
        rail.Children.Add(nav);

        railFocus = Button("Focus timer", () => OpenFocus(), primary: true);
        railFocus.HorizontalContentAlignment = HorizontalAlignment.Left;
        railFocus.MinHeight = 40;
        railFocus.ToolTip = "Open focus timer (Ctrl+F)";
        var footer = Vertical(LineRule(Paint("#424C3F")), Gap(16), railFocus, Gap(10), railStatus);
        footer.Margin = new Thickness(19, 0, 19, 22);
        DockPanel.SetDock(footer, Dock.Bottom);
        rail.Children.Add(footer);
        rail.Children.Add(new Border());
        root.Children.Add(rail);

        var main = new Grid();
        main.RowDefinitions.Add(new RowDefinition { Height = new GridLength(57) });
        main.RowDefinitions.Add(new RowDefinition());
        Grid.SetColumn(main, 1);
        root.Children.Add(main);
        var top = new DockPanel { Margin = new Thickness(27, 0, 27, 0), LastChildFill = true };
        localDate.VerticalAlignment = VerticalAlignment.Center;
        sectionTitle.VerticalAlignment = VerticalAlignment.Center;
        DockPanel.SetDock(localDate, Dock.Right);
        top.Children.Add(localDate);
        top.Children.Add(sectionTitle);
        main.Children.Add(new Border { Background = Paper, BorderBrush = Line,
            BorderThickness = new Thickness(0, 0, 0, 1), Child = top });
        pageScroll.Padding = new Thickness(26, 24, 26, 28);
        Grid.SetRow(pageScroll, 1);
        main.Children.Add(pageScroll);
        notice = new Border
        {
            Background = PaleGreen, BorderBrush = Green, BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(8), Child = noticeText, Padding = new Thickness(13, 8, 13, 8),
            HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Bottom,
            Margin = new Thickness(20, 0, 23, 17), Visibility = Visibility.Collapsed, IsHitTestVisible = false,
            MaxWidth = 420
        };
        AutomationProperties.SetLiveSetting(noticeText, AutomationLiveSetting.Polite);
        Grid.SetRow(notice, 1);
        main.Children.Add(notice);
        var openFocus = new RoutedCommand();
        InputBindings.Add(new KeyBinding(openFocus, Key.F, ModifierKeys.Control));
        CommandBindings.Add(new CommandBinding(openFocus, (_, _) => OpenFocus()));
        for (var i = 0; i < Destinations.Length; i++)
        {
            var destination = Destinations[i].Name;
            var shortcut = new RoutedCommand();
            InputBindings.Add(new KeyBinding(shortcut, (Key)((int)Key.D1 + i), ModifierKeys.Control));
            CommandBindings.Add(new CommandBinding(shortcut, (_, _) => ShowPage(destination)));
        }
        timer = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(200) };
        timer.Tick += (_, _) => Tick();
        timer.Start();
        Closing += (_, args) =>
        {
            if (clock is not null && !Checkpoint(showError: true)) args.Cancel = true;
        };
        Closed += (_, _) => timer.Stop();
        ContentRendered += (_, _) =>
        {
            if (Data.Pending is not null && clock is null) Recover();
        };
        ShowPage("Dashboard");
    }

    private void ShowPage(string page, bool keepScroll = false)
    {
        var offset = keepScroll ? pageScroll.VerticalOffset : 0;
        currentPage = page;
        sectionTitle.Text = page == "Focus timer" ? "Focus timer" : "Learning space  /  " + page;
        renderedDay = StudyCalendar.Today;
        localDate.Text = renderedDay.ToString("ddd, dd MMM yyyy", CultureInfo.CurrentCulture);
        foreach (var (name, button) in navButtons)
            button.Background = name == page ? SidebarActive : Brushes.Transparent;
        var body = page switch
        {
            "Activity" => BuildActivity(),
            "Workspace" => BuildWorkspace(),
            "Roadmap" => BuildRoadmap(),
            "Settings" => BuildSettings(),
            "Focus timer" => BuildFocus(),
            _ => BuildDashboard()
        };
        body.MaxWidth = 1210;
        pageScroll.Content = body;
        pageScroll.ScrollToVerticalOffset(offset);
        UpdateTimerUI();
    }

    private bool Save(StudyData next)
    {
        try { store.Save(next); return true; }
        catch (Exception ex)
        {
            MessageBox.Show(this, $"Your changes could not be saved.\n\n{ex.Message}", Title,
                MessageBoxButton.OK, MessageBoxImage.Error);
            return false;
        }
    }

    private void Notify(string message)
    {
        noticeText.Text = message;
        notice.Visibility = Visibility.Visible;
        var close = new DispatcherTimer { Interval = TimeSpan.FromSeconds(4), Tag = message };
        close.Tick += (_, _) =>
        {
            if (Equals(close.Tag, noticeText.Text)) notice.Visibility = Visibility.Collapsed;
            close.Stop();
        };
        close.Start();
    }

    private static SolidColorBrush Paint(string hex)
    {
        var brush = new SolidColorBrush((Color)ColorConverter.ConvertFromString(hex));
        brush.Freeze();
        return brush;
    }

    private static Brush ColorFor(Pillar pillar) => PillarColors[pillar.Color % PillarColors.Length];
    private static TextBlock Text(string text, double size = 14, Brush? color = null, FontWeight? weight = null) =>
        new() { Text = text, FontSize = size, Foreground = color ?? Ink, FontWeight = weight ?? FontWeights.Normal,
            TextWrapping = TextWrapping.Wrap, VerticalAlignment = VerticalAlignment.Center };

    private static TextBlock Overline(string text, Brush? color = null) => Text(text, 11, color ?? Green, FontWeights.Bold);
    private static TextBlock Head(string text, double size = 20) => Text(text, size, Ink, FontWeights.SemiBold);
    private static TextBlock Glyph(string glyph, double size, Brush color) => new()
    {
        Text = glyph, FontFamily = new FontFamily("Segoe MDL2 Assets"), FontSize = size, Foreground = color,
        HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center
    };
    private static FrameworkElement Gap(double height) => new Border { Height = height };
    private static FrameworkElement LineRule(Brush? color = null) => new Border { Height = 1, Background = color ?? Line };

    private static StackPanel Vertical(params UIElement[] children)
    {
        var panel = new StackPanel();
        foreach (var child in children) panel.Children.Add(child);
        return panel;
    }

    private static StackPanel Horizontal(params UIElement[] children)
    {
        var panel = new StackPanel { Orientation = Orientation.Horizontal };
        foreach (var child in children)
        {
            if (panel.Children.Count > 0 && child is FrameworkElement element)
                element.Margin = new Thickness(9, 0, 0, 0);
            panel.Children.Add(child);
        }
        return panel;
    }

    private static WrapPanel Actions(params UIElement[] children)
    {
        var panel = new WrapPanel();
        foreach (var child in children) AddAction(panel, child);
        return panel;
    }

    private static void AddAction(WrapPanel panel, UIElement child)
    {
        if (child is FrameworkElement element) element.Margin = new Thickness(0, 0, 8, 7);
        panel.Children.Add(child);
    }

    private static Button Button(string text, Action run, bool primary = false)
    {
        var button = new Button { Content = text, HorizontalContentAlignment = HorizontalAlignment.Center };
        AutomationProperties.SetName(button, text.Replace("_", ""));
        if (primary)
        {
            button.Background = Orange;
            button.BorderBrush = Orange;
            button.Foreground = Sidebar;
        }
        button.Click += (_, _) => run();
        return button;
    }

    private static Border Card(UIElement child, Brush? background = null, int padding = 19) =>
        new() { Child = child, Background = background ?? White, BorderBrush = Line, BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(12), Padding = new Thickness(padding) };

    private static Border Badge(string label, Brush? background = null, Brush? color = null) => new()
    {
        Child = Text(label, 12, color ?? Green, FontWeights.SemiBold), Background = background ?? PaleGreen,
        CornerRadius = new CornerRadius(5), Padding = new Thickness(7, 3, 7, 4),
        HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Center
    };

    private static Border Dot(Brush color, double size = 8) => new()
    {
        Width = size, Height = size, CornerRadius = new CornerRadius(size / 2), Background = color,
        VerticalAlignment = VerticalAlignment.Center
    };

    private static StackPanel Heading(string eyebrow, string title, string detail) =>
        Vertical(Overline(eyebrow), Gap(5), Head(title, 34), Gap(6), Text(detail, 14, Muted), Gap(20));

    private static Grid Columns(UIElement left, UIElement right, double leftWeight = 1, double rightWeight = 1)
    {
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(leftWeight, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(14) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(rightWeight, GridUnitType.Star) });
        grid.Children.Add(left);
        Grid.SetColumn(right, 2);
        grid.Children.Add(right);
        return grid;
    }

    private static DockPanel Split(UIElement left, UIElement right)
    {
        var panel = new DockPanel();
        DockPanel.SetDock(right, Dock.Right);
        panel.Children.Add(right);
        panel.Children.Add(left);
        return panel;
    }

    private static TextBox Input(string value = "", double width = double.NaN, bool multiline = false) => new()
    {
        Text = value, Width = width, AcceptsReturn = multiline, TextWrapping = multiline ? TextWrapping.Wrap : TextWrapping.NoWrap,
        MinHeight = multiline ? 66 : 35, VerticalScrollBarVisibility = multiline ? ScrollBarVisibility.Auto : ScrollBarVisibility.Hidden
    };

    private static ComboBox Choices<T>(IEnumerable<T> values, T? selection = default, double width = double.NaN)
    {
        var combo = new ComboBox { ItemsSource = values.ToList(), Width = width };
        if (selection is not null) combo.SelectedItem = selection;
        return combo;
    }

    private static FrameworkElement Field(string label, Control input)
    {
        AutomationProperties.SetName(input, label);
        return Vertical(Text(label, 13, Ink, FontWeights.SemiBold), Gap(5), input, Gap(13));
    }

    private static void Label(Control input, string label) => AutomationProperties.SetName(input, label);
    private static string Clean(TextBox input) => input.Text.Trim();

    private static void FocusWhenShown(Control control)
    {
        control.Loaded += (_, _) => control.Dispatcher.BeginInvoke(() =>
        {
            if (control.IsVisible && Window.GetWindow(control)?.IsActive == true) control.Focus();
        }, DispatcherPriority.Input);
    }

    private static void SetItem<T>(List<T> items, Func<T, bool> match, T value)
    {
        var index = items.FindIndex(x => match(x));
        if (index >= 0) items[index] = value;
        else items.Add(value);
    }

    private bool Confirm(string title, string message) =>
        MessageBox.Show(this, message, title, MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) == MessageBoxResult.Yes;

    private void Form(string title, string intro, StackPanel fields, string submit, Func<string?> commit,
        Control? first = null, int width = 530)
    {
        var error = Text("", 13, Rust);
        error.Visibility = Visibility.Collapsed;
        var popup = new Window
        {
            Owner = this, Title = title, Width = width, SizeToContent = SizeToContent.Height,
            MaxHeight = Math.Max(380, Math.Min(SystemParameters.WorkArea.Height - 56, 790)),
            WindowStartupLocation = WindowStartupLocation.CenterOwner, ResizeMode = ResizeMode.NoResize, ShowInTaskbar = false,
            Background = Paper
        };
        var save = Button(submit, () =>
        {
            var message = commit();
            if (message is null) { popup.DialogResult = true; return; }
            error.Text = message;
            error.Visibility = Visibility.Visible;
        }, true);
        save.IsDefault = true;
        var cancel = Button("Cancel", () => popup.DialogResult = false);
        cancel.IsCancel = true;
        var header = Vertical(Head(title, 25), Gap(5), Text(intro, 14, Muted), Gap(20));
        var buttons = Actions(save, cancel);
        var body = Vertical(header, fields, error, Gap(8), buttons);
        body.Margin = new Thickness(25, 21, 22, 17);
        popup.Content = new ScrollViewer { Content = body, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        popup.Loaded += (_, _) => (first ?? save).Focus();
        popup.ShowDialog();
    }
}

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Shapes;

namespace StudyCompanion;

internal sealed partial class MainWindow
{
    private FrameworkElement BuildDashboard()
    {
        var today = StudyCalendar.Today;
        var monday = StudyCalendar.Monday(today);
        var daily = StudyCalendar.DayTotal(Data.Sessions, today);
        var weekly = Data.Sessions.Sum(s => StudyCalendar.Between(s, StudyCalendar.Midnight(monday),
            StudyCalendar.Midnight(monday.AddDays(7))));
        var lifetime = Data.Sessions.Sum(s => s.Seconds);
        var activePillars = Data.Pillars.Where(p => !p.Archived).ToList();
        var body = Heading("YOUR LEARNING SPACE", "Dashboard",
            "Make time for what you want to learn.");
        body.Children.Add(DashboardHero(activePillars.Count == 0));
        body.Children.Add(Gap(15));
        body.Children.Add(Columns(OverviewMetric("TODAY", daily, "Study time today", "\uE787"),
            Columns(OverviewMetric("THIS WEEK", weekly, "Monday through Sunday", "\uE787"),
                OverviewMetric("ALL TIME", lifetime, "Across all pillars", "\uE81C")), 1, 2.055));
        body.Children.Add(Gap(15));

        var targets = Vertical(Head("Study targets"), Gap(3), Text("Make steady progress across the week.", 13, Muted),
            Gap(15), TargetRow("Today", daily, Data.Settings.DayMinutes[StudyCalendar.DayIndex(today)]), Gap(11),
            TargetRow("This week", weekly, Data.Settings.WeeklyMinutes));
        var days = new HashSet<DateOnly>();
        foreach (var span in Data.Sessions.SelectMany(s => s.Spans))
        {
            var first = DateOnly.FromDateTime(span.Start.LocalDateTime);
            var last = DateOnly.FromDateTime(span.End.AddTicks(-1).LocalDateTime);
            for (var day = first; day <= last; day = day.AddDays(1)) days.Add(day);
        }
        var average = Data.Sessions.Count > 0 ? lifetime / Data.Sessions.Count : 0;
        var longest = Data.Sessions.Count > 0 ? Data.Sessions.Max(s => s.Seconds) : 0;
        var totals = Vertical(Head("Study record"), Gap(3), Text("A look at your habits over time.", 13, Muted),
            Gap(14), Columns(QuickStat("Days studied", days.Count.ToString()), QuickStat("Sessions completed", Data.Sessions.Count.ToString())),
            Gap(12), Columns(QuickStat("Average session", StudyCalendar.Duration(average)),
                QuickStat("Longest session", StudyCalendar.Duration(longest))));
        body.Children.Add(Columns(Card(targets), Card(totals)));
        body.Children.Add(Gap(15));

        var due = Data.Tasks.Where(t => t.Status != TaskStatus.Completed && t.Due is { } date && date <= today &&
            activePillars.Any(p => p.Id == t.PillarId)).OrderBy(t => t.Due).ThenByDescending(t => t.Priority).ToList();
        var duePanel = Vertical(Head("Due now"), Gap(3), Text("Due today or overdue", 13, Muted), Gap(12));
        if (due.Count == 0)
            duePanel.Children.Add(Text("You’re all caught up.", 14, Muted));
        foreach (var task in due)
        {
            var destination = Button(task.Title, () => { workspacePillar = task.PillarId; showCompleted = false; ShowPage("Workspace"); });
            destination.Content = Text(task.Title, 13, Ink, FontWeights.SemiBold);
            destination.HorizontalAlignment = HorizontalAlignment.Left;
            duePanel.Children.Add(Split(destination, DueBadge(task.Due)));
            duePanel.Children.Add(Vertical(Gap(3), Text(Data.PillarName(task.PillarId), 12, Muted), Gap(8)));
        }

        var pillarPanel = Vertical(Head("Time by pillar"), Gap(3), Text("All-time study time", 13, Muted), Gap(12));
        var byPillar = Data.Sessions.GroupBy(s => s.PillarId).Select(g => (Pillar: Data.Pillars.First(p => p.Id == g.Key),
            Seconds: g.Sum(s => s.Seconds))).OrderByDescending(p => p.Seconds).ToList();
        if (byPillar.Count == 0) pillarPanel.Children.Add(Text("Your first session will appear here.", 14, Muted));
        foreach (var (pillar, seconds) in byPillar)
        {
            pillarPanel.Children.Add(Split(Text(pillar.Name + (pillar.Archived ? " (archived)" : ""), 13, Ink, FontWeights.SemiBold),
                Text(StudyCalendar.Duration(seconds), 13, Muted)));
            pillarPanel.Children.Add(Vertical(Gap(5), Meter(seconds / lifetime, ColorFor(pillar)), Gap(10)));
        }
        body.Children.Add(Columns(Card(duePanel), Card(pillarPanel)));
        return body;
    }

    private FrameworkElement DashboardHero(bool needsPillar)
    {
        var accent = Paint("#DCE7CF");
        var action = Button(clock is not null || Data.Pending is not null ? "Return to focus   →" : "Start focus session   →",
            () => OpenFocus(), true);
        action.HorizontalAlignment = HorizontalAlignment.Left;
        action.MinHeight = 42;
        action.Padding = new Thickness(15, 8, 15, 8);
        var content = Vertical(Overline("FOCUS STUDIO", Paint("#F4BC8C")), Gap(8),
            Text("Ready to study?", 30, White, FontWeights.SemiBold), Gap(5),
            Text(needsPillar ? "Create your first pillar, then start a session in it." :
                "Choose a pillar and give the next block of time a purpose.", 14, accent), Gap(17), action);
        content.MaxWidth = 430;
        content.HorizontalAlignment = HorizontalAlignment.Left;
        content.Margin = new Thickness(23, 20, 14, 22);

        var visual = new Viewbox { Width = 235, Height = 168, Margin = new Thickness(0, 2, 12, 0),
            VerticalAlignment = VerticalAlignment.Center, IsHitTestVisible = false };
        var canvas = new Canvas { Width = 242, Height = 172 };
        visual.Child = canvas;
        var strokes = Paint("#5D725E");
        var light = Paint("#DBAD81");
        void Put(UIElement item, double x, double y)
        {
            Canvas.SetLeft(item, x);
            Canvas.SetTop(item, y);
            canvas.Children.Add(item);
        }
        for (var i = 0; i < 4; i++)
        {
            var size = 56 + i * 28;
            Put(new Ellipse { Width = size, Height = size, Stroke = i == 1 ? light : strokes,
                StrokeThickness = i == 1 ? 1.4 : 1 }, 123 - size / 2d, 86 - size / 2d);
        }
        Put(new Line { X1 = 0, Y1 = 0, X2 = 200, Y2 = 0, Stroke = strokes, StrokeThickness = 1 }, 23, 86);
        Put(new Line { X1 = 0, Y1 = 0, X2 = 0, Y2 = 160, Stroke = strokes, StrokeThickness = 1 }, 123, 6);
        Put(new Ellipse { Width = 27, Height = 27, Fill = Orange }, 109.5, 72.5);
        Put(new Ellipse { Width = 10, Height = 10, Fill = light }, 164, 39);
        Put(new Ellipse { Width = 7, Height = 7, Fill = Paint("#A7BA97") }, 73, 115);
        Put(new Ellipse { Width = 5, Height = 5, Fill = light }, 189, 123);
        var layout = Split(content, visual);
        return new Border { Child = layout, Background = Paint("#303F32"), CornerRadius = new CornerRadius(14), ClipToBounds = true };
    }

    private static Border OverviewMetric(string label, double seconds, string note, string glyph)
    {
        var emblem = new Border { Background = PaleGreen, Width = 30, Height = 28,
            CornerRadius = new CornerRadius(6), Child = Glyph(glyph, 13, Green) };
        return Card(Vertical(Split(Overline(label), emblem), Gap(2), Head(StudyCalendar.Duration(seconds), 27),
            Gap(1), Text(note, 12, Muted)), padding: 15);
    }

    private static FrameworkElement QuickStat(string name, string value) =>
        Vertical(Head(value, 18), Text(name, 12, Muted));

    private static FrameworkElement Meter(double fraction, Brush? brush = null)
    {
        var meter = new ProgressBar
        {
            Height = 8, Minimum = 0, Maximum = 1, Value = Math.Clamp(fraction, 0, 1),
            Foreground = brush ?? Green, Background = PaleGreen, BorderThickness = new Thickness(0)
        };
        meter.Focusable = false;
        return meter;
    }

    private static FrameworkElement TargetRow(string title, double seconds, int targetMinutes)
    {
        var target = targetMinutes * 60d;
        var label = targetMinutes > 0 ? $"{StudyCalendar.Duration(seconds)} / {StudyCalendar.Duration(target)}" :
            $"{StudyCalendar.Duration(seconds)} studied · No target";
        var met = targetMinutes > 0 && seconds >= target;
        return Vertical(Split(Text(title, 13, Ink, FontWeights.SemiBold), Text(met ? label + " · Met" : label, 12, Muted)),
            Gap(6), Meter(target > 0 ? seconds / target : 0));
    }
}

using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;

namespace StudyCompanion;

internal sealed partial class MainWindow
{
    private static readonly DateOnly FirstActivityDate = new(1900, 1, 8);
    private static readonly DateOnly LastActivityDate = new(9998, 12, 24);
    private DateOnly activityDay = StudyCalendar.Today;
    private Guid? activityPillar;
    private string activitySearch = "";

    private FrameworkElement BuildActivity()
    {
        var body = Heading("HISTORY & REVIEW", "Activity", "See when you studied and how the week is shaping up.");
        var picker = new DatePicker
        {
            Width = 139,
            SelectedDate = activityDay.ToDateTime(TimeOnly.MinValue),
            DisplayDateStart = FirstActivityDate.ToDateTime(TimeOnly.MinValue),
            DisplayDateEnd = LastActivityDate.ToDateTime(TimeOnly.MinValue)
        };
        Label(picker, "Activity date");
        var search = Input(activitySearch, 253);
        search.ToolTip = "Search by subject, intention, task, resource, or date";
        Label(search, "Search study history");
        var filter = new ComboBox { Width = 178 };
        Label(filter, "Filter history by pillar");
        SetPicks(filter, Data.Pillars.OrderBy(p => p.Name), p => p.Id == activityPillar, "All pillars");
        var views = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch };
        var review = new ContentControl { HorizontalContentAlignment = HorizontalAlignment.Stretch };
        var dayTitle = Head("", 22);
        var previous = Button("← Previous", () => SelectDay(activityDay.AddDays(-1)));
        var next = Button("Next →", () => SelectDay(activityDay.AddDays(1)));

        void SelectDay(DateOnly day)
        {
            if (day < FirstActivityDate || day > LastActivityDate) return;
            picker.SelectedDate = day.ToDateTime(TimeOnly.MinValue);
        }
        void RefreshDay()
        {
            dayTitle.Text = activityDay.ToString("dddd, d MMMM yyyy", CultureInfo.CurrentCulture);
            previous.IsEnabled = activityDay > FirstActivityDate;
            next.IsEnabled = activityDay < LastActivityDate;
            var sessions = VisibleSessions(activityDay);
            views.Content = Columns(BuildTimeline(sessions, activityDay), BuildHistory(sessions, activityDay), 1.1, 1);
        }
        picker.SelectedDateChanged += (_, _) =>
        {
            if (picker.SelectedDate is not { } date) { SelectDay(activityDay); return; }
            activityDay = DateOnly.FromDateTime(date);
            RefreshDay();
            review.Content = BuildWeeklyReview(activityDay);
        };
        filter.SelectionChanged += (_, _) =>
        {
            activityPillar = (filter.SelectedItem as Pick<Pillar>)?.Value?.Id;
            RefreshDay();
        };
        search.TextChanged += (_, _) =>
        {
            activitySearch = search.Text;
            RefreshDay();
        };
        RefreshDay();
        review.Content = BuildWeeklyReview(activityDay);
        body.Children.Add(Actions(previous, Button("Today", () => SelectDay(StudyCalendar.Today)), next, picker,
            Button("Log study manually", () => EditSession(null), true)));
        body.Children.Add(Vertical(Gap(5), Actions(Field("Pillar filter", filter), Field("Search history", search)),
            dayTitle, Gap(13), views, Gap(15), review));
        return body;
    }

    private List<Session> VisibleSessions(DateOnly day)
    {
        var start = StudyCalendar.Midnight(day);
        var end = StudyCalendar.Midnight(day.AddDays(1));
        var terms = activitySearch.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        return Data.Sessions.Where(s => s.Start < end && s.End > start && (activityPillar is null || s.PillarId == activityPillar) &&
            StudyCalendar.Between(s, start, end) > 0 && Matches(s)).OrderBy(s => s.Start).ToList();

        bool Matches(Session session)
        {
            if (terms.Length == 0) return true;
            var pillar = Data.Pillars.First(p => p.Id == session.PillarId);
            string Dates(DateTimeOffset time) => time.ToLocalTime().ToString("yyyy-MM-dd") + " " +
                time.ToLocalTime().ToString("d") + " " + time.ToLocalTime().ToString("D");
            var words = string.Join(" ", pillar.Name, pillar.Description, session.Intention,
                Data.TaskName(session), session.TaskTitle, Data.ResourceName(session), session.ResourceTitle,
                Dates(session.Start), Dates(session.End), day.ToString("yyyy-MM-dd"), day.ToString("D"));
            return terms.All(t => Contains(words, t));
        }
    }

    private Border BuildHistory(List<Session> sessions, DateOnly day)
    {
        var panel = Vertical(Head("Session history"), Gap(3), Text($"{sessions.Count} session{(sessions.Count == 1 ? "" : "s")} shown", 13, Muted), Gap(13));
        if (sessions.Count == 0)
            panel.Children.Add(Text("No sessions match this date and filter.", 14, Muted));
        foreach (var session in sessions)
        {
            var pillar = Data.Pillars.First(p => p.Id == session.PillarId);
            var title = Columns(Dot(ColorFor(pillar)), Head(pillar.Name, 15), 0.08, 1);
            var label = $"{LocalTime(session.Start)} – {LocalTime(session.End)}  ·  {StudyCalendar.Duration(session.Seconds)} active";
            if (DateOnly.FromDateTime(session.Start.LocalDateTime) != day || DateOnly.FromDateTime(session.End.LocalDateTime) != day)
                label += "  ·  Spans dates";
            var open = Button($"{pillar.Name}, {label}", () => SessionDetails(session));
            open.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            open.Content = Vertical(title, Gap(5), Text(label, 12, Muted));
            if (session.Intention.Length > 0)
                ((StackPanel)open.Content).Children.Add(Text(session.Intention, 13, Muted));
            panel.Children.Add(open);
            panel.Children.Add(Gap(7));
        }
        var card = Card(panel, padding: 16);
        card.VerticalAlignment = VerticalAlignment.Top;
        return card;
    }

    private sealed record TimelineSlot(double Top, int Lane, Button Button);

    private Border BuildTimeline(List<Session> sessions, DateOnly day)
    {
        const double perHour = 42;
        const double timeLabel = 58;
        const double minimumBlock = 20;
        var start = StudyCalendar.Midnight(day);
        var end = StudyCalendar.Midnight(day.AddDays(1));
        var hours = (end - start).TotalHours;
        var canvas = new Canvas { Height = hours * perHour + 4, ClipToBounds = true, Background = Paper };
        var rules = new List<Border>();
        for (var hour = 0; hour < hours; hour++)
        {
            var rule = new Border { Background = Line, Height = 1 };
            Canvas.SetLeft(rule, timeLabel);
            Canvas.SetTop(rule, hour * perHour + 3);
            canvas.Children.Add(rule);
            rules.Add(rule);
            var label = Text(start.AddHours(hour).ToLocalTime().ToString("HH:mm"), 11, Muted);
            Canvas.SetLeft(label, 9);
            Canvas.SetTop(label, hour * perHour + 4);
            canvas.Children.Add(label);
        }
        var groups = new List<List<TimelineSlot>>();
        var lanes = new List<double>();
        var groupEnd = -1d;
        foreach (var session in sessions)
        {
            var top = Math.Clamp((session.Start - start).TotalHours * perHour, 0, hours * perHour - minimumBlock);
            var bottom = Math.Clamp((session.End - start).TotalHours * perHour, top + minimumBlock, hours * perHour);
            if (top >= groupEnd)
            {
                groups.Add([]);
                lanes.Clear();
                groupEnd = -1;
            }
            var lane = lanes.FindIndex(at => at <= top);
            if (lane < 0) { lane = lanes.Count; lanes.Add(bottom); }
            else lanes[lane] = bottom;
            groupEnd = Math.Max(groupEnd, bottom);
            var pillar = Data.Pillars.First(p => p.Id == session.PillarId);
            var button = Button($"{pillar.Name}, {LocalTime(session.Start)}", () => SessionDetails(session));
            button.Content = Text(pillar.Name, 11, Ink, FontWeights.SemiBold);
            button.ToolTip = $"{pillar.Name} · {LocalTime(session.Start)}–{LocalTime(session.End)}";
            button.MinHeight = 0;
            button.MinWidth = 0;
            button.Padding = new Thickness(4, 0, 2, 0);
            button.BorderThickness = new Thickness(4, 1, 1, 1);
            button.BorderBrush = ColorFor(pillar);
            button.Height = Math.Max(1, bottom - top - 1);
            button.ClipToBounds = true;
            Canvas.SetTop(button, top + 3);
            canvas.Children.Add(button);
            groups[^1].Add(new(top, lane, button));
        }
        canvas.SizeChanged += (_, _) =>
        {
            var width = Math.Max(0, canvas.ActualWidth - timeLabel - 5);
            foreach (var rule in rules) rule.Width = width;
            foreach (var group in groups)
            {
                var column = width / (group.Max(slot => slot.Lane) + 1);
                foreach (var slot in group)
                {
                    Canvas.SetLeft(slot.Button, timeLabel + slot.Lane * column);
                    slot.Button.Width = Math.Max(0, column - 3);
                }
            }
        };
        var scroller = new ScrollViewer
        {
            Height = 332, Content = canvas, VerticalScrollBarVisibility = ScrollBarVisibility.Visible,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled
        };
        Label(scroller, "Hourly study timeline");
        scroller.Loaded += (_, _) => scroller.Dispatcher.BeginInvoke(() =>
            scroller.ScrollToVerticalOffset(Math.Max(0, groups.FirstOrDefault()?.FirstOrDefault()?.Top - perHour ?? 7 * perHour)),
            DispatcherPriority.Loaded);
        return Card(Vertical(Head("Hourly timeline"), Gap(3), Text("Local time · select a block for details", 13, Muted),
            Gap(12), scroller), padding: 16);
    }

    private FrameworkElement BuildWeeklyReview(DateOnly date)
    {
        var monday = StudyCalendar.Monday(date);
        var sunday = monday.AddDays(6);
        var start = StudyCalendar.Midnight(monday);
        var end = StudyCalendar.Midnight(monday.AddDays(7));
        var total = Data.Sessions.Sum(s => StudyCalendar.Between(s, start, end));
        var dayRows = Vertical(Head("By day", 16), Gap(9));
        for (var day = monday; day <= sunday; day = day.AddDays(1))
        {
            dayRows.Children.Add(TargetRow(day.ToString("ddd, dd MMM"), StudyCalendar.DayTotal(Data.Sessions, day),
                Data.Settings.DayMinutes[StudyCalendar.DayIndex(day)]));
            dayRows.Children.Add(Gap(8));
        }
        var pillarRows = Vertical(Head("By pillar", 16), Gap(9));
        foreach (var group in Data.Sessions.GroupBy(s => s.PillarId)
            .Select(g => (Pillar: Data.Pillars.First(p => p.Id == g.Key), Seconds: g.Sum(s => StudyCalendar.Between(s, start, end))))
            .Where(g => g.Seconds > 0).OrderByDescending(g => g.Seconds))
        {
            pillarRows.Children.Add(Split(Text(group.Pillar.Name, 13, Ink, FontWeights.SemiBold),
                Text(StudyCalendar.Duration(group.Seconds), 12, Muted)));
            pillarRows.Children.Add(Vertical(Gap(5), Meter(group.Seconds / total, ColorFor(group.Pillar)), Gap(9)));
        }
        if (total == 0) pillarRows.Children.Add(Text("No study logged for this week.", 13, Muted));
        return Card(Vertical(Overline("WEEK AT A GLANCE"), Gap(6), Head("Weekly review"), Gap(4),
            Text($"{monday:dd MMM yyyy} – {sunday:dd MMM yyyy}", 13, Muted), Gap(13),
            TargetRow("Weekly target", total, Data.Settings.WeeklyMinutes), Gap(17), Columns(dayRows, pillarRows)));
    }

    private static string LocalTime(DateTimeOffset value) => value.ToLocalTime().ToString("HH:mm:ss");
    private static string LocalStamp(DateTimeOffset value) => value.ToLocalTime().ToString("ddd, dd MMM yyyy · HH:mm:ss");

    private void SessionDetails(Session session)
    {
        var details = Vertical(Overline("SESSION DETAILS"), Gap(6), Head(Data.PillarName(session.PillarId), 25), Gap(8),
            Text($"Started  ·  {LocalStamp(session.Start)}"), Gap(4), Text($"Ended  ·  {LocalStamp(session.End)}"),
            Gap(4), Text($"Active time  ·  {StudyCalendar.Duration(session.Seconds)} ({StudyCalendar.Clock(session.Seconds)})"),
            Gap(4), Text($"Source  ·  {session.Source}", 13, Muted), Gap(14),
            Text(session.Intention.Length > 0 ? "Intention  ·  " + session.Intention : "No intention recorded.", 14),
            Gap(6), Text(LinkSummary(session).Length > 0 ? LinkSummary(session) : "No linked task or resource.", 13, Muted), Gap(20));
        var popup = new Window
        {
            Owner = this, Title = "Session details", Width = 500, SizeToContent = SizeToContent.Height,
            WindowStartupLocation = WindowStartupLocation.CenterOwner, Background = Paper,
            MaxHeight = Math.Min(SystemParameters.WorkArea.Height - 56, 700),
            ResizeMode = ResizeMode.NoResize, ShowInTaskbar = false
        };
        var close = Button("Close", popup.Close);
        close.IsCancel = true;
        var edit = false;
        details.Children.Add(Actions(Button("Edit session", () => { edit = true; popup.Close(); }, true),
            Button("Delete session", () =>
            {
                if (MessageBox.Show(popup, "Permanently delete this study entry?", "Delete session?",
                    MessageBoxButton.YesNo, MessageBoxImage.Question, MessageBoxResult.No) != MessageBoxResult.Yes) return;
                if (!Save(Data with { Sessions = Data.Sessions.Where(s => s.Id != session.Id).ToList() })) return;
                popup.Close();
                ShowPage("Activity", true);
                Notify("Session deleted.");
            }), close));
        details.Margin = new Thickness(24, 21, 22, 17);
        popup.Content = new ScrollViewer { Content = details, VerticalScrollBarVisibility = ScrollBarVisibility.Auto };
        popup.ShowDialog();
        if (edit) EditSession(session);
    }

    private sealed record HistoryLink(Guid? Id, string Title)
    {
        public override string ToString() => Title;
    }

    private void EditSession(Session? existing)
    {
        if (Data.Pillars.Count == 0)
        {
            EditPillar(null, _ => Dispatcher.BeginInvoke(() => EditSession(null), DispatcherPriority.Background));
            return;
        }
        var all = Data.Pillars.OrderBy(p => p.Archived).ThenBy(p => p.Name).ToList();
        var pillar = Choices(all, all.FirstOrDefault(p => p.Id == (existing?.PillarId ?? activityPillar)) ?? all[0]);
        var now = DateTime.Now;
        var defaultStart = activityDay == StudyCalendar.Today ? now.AddMinutes(-Data.Settings.FocusMinutes) :
            activityDay.ToDateTime(new TimeOnly(9, 0));
        var from = existing?.Start.LocalDateTime ?? defaultStart;
        var to = existing?.End.LocalDateTime ?? defaultStart.AddMinutes(Data.Settings.FocusMinutes);
        DatePicker DateInput(DateTime date) => new() { SelectedDate = date.Date, DisplayDateStart = new DateTime(1900, 1, 1),
            DisplayDateEnd = new DateTime(9998, 12, 31) };
        var startDate = DateInput(from);
        var endDate = DateInput(to);
        var startTime = Input(from.ToString("HH:mm:ss"));
        var endTime = Input(to.ToString("HH:mm:ss"));
        var defaultMinutes = existing is null ? "" : (existing.Seconds / 60).ToString("0.######", CultureInfo.CurrentCulture);
        var minutes = Input(defaultMinutes);
        var intention = Input(existing?.Intention ?? "", multiline: true);
        var task = new ComboBox();
        var resource = new ComboBox();

        void LinkItems()
        {
            if (pillar.SelectedItem is not Pillar subject) return;
            var same = existing?.PillarId == subject.Id;
            Populate(task, Data.Tasks.Where(t => t.PillarId == subject.Id).Select(t => new HistoryLink(t.Id, t.Title)),
                same ? existing?.TaskId : null, same ? existing?.TaskTitle : null, "No task");
            Populate(resource, Data.Resources.Where(r => r.PillarId == subject.Id).Select(r => new HistoryLink(r.Id, r.Title)),
                same ? existing?.ResourceId : null, same ? existing?.ResourceTitle : null, "No resource");
        }
        pillar.SelectionChanged += (_, _) => LinkItems();
        LinkItems();
        var fields = Vertical(Field("Pillar", pillar), Columns(Field("Start date", startDate), Field("Start time (24-hour)", startTime)),
            Columns(Field("End date", endDate), Field("End time (24-hour)", endTime)), Field("Active minutes (blank uses full interval)", minutes),
            Field("Intention (optional)", intention), Columns(Field("Task (optional)", task), Field("Resource (optional)", resource)));
        Form(existing is null ? "Log study manually" : "Edit study session",
            "Use local dates and times. Enter active minutes if you took breaks.", fields, "Save session", () =>
            {
                if (!ParseLocal(startDate, startTime, existing?.Start, out var start) ||
                    !ParseLocal(endDate, endTime, existing?.End, out var end)) return "Enter valid local dates and times (HH:mm or HH:mm:ss).";
                if (end <= start) return "The end must be after the start.";
                if (end > DateTimeOffset.Now) return "A completed session must end in the past.";
                var sameTiming = existing is not null && start == existing.Start && end == existing.End && Clean(minutes) == defaultMinutes;
                var available = (end - start).TotalSeconds;
                var seconds = sameTiming ? existing!.Seconds : available;
                if (!sameTiming && Clean(minutes).Length > 0)
                {
                    if (!double.TryParse(Clean(minutes), NumberStyles.AllowDecimalPoint, CultureInfo.CurrentCulture, out var entered) ||
                        entered <= 0 || entered * 60 > available + 0.001)
                        return "Active minutes must be positive and fit within the selected interval.";
                    seconds = Math.Min(entered * 60, available);
                }
                var taskLink = (HistoryLink)task.SelectedItem;
                var resourceLink = (HistoryLink)resource.SelectedItem;
                // With an edited interval and no recorded pause times, distribute active time across the entered interval.
                var spans = sameTiming ? existing!.Spans : [new ActiveSpan(start, end, seconds)];
                var session = new Session(existing?.Id ?? Guid.NewGuid(), ((Pillar)pillar.SelectedItem).Id, start, end,
                    Clean(intention), taskLink.Id, taskLink.Id is null ? "" : taskLink.Title,
                    resourceLink.Id, resourceLink.Id is null ? "" : resourceLink.Title, spans, existing?.Source ?? "Manual");
                var sessions = Data.Sessions.ToList();
                SetItem(sessions, s => s.Id == session.Id, session);
                if (!Save(Data with { Sessions = sessions })) return "The session could not be saved.";
                var correctedDay = DateOnly.FromDateTime(start.LocalDateTime);
                activityDay = correctedDay < FirstActivityDate ? FirstActivityDate : correctedDay > LastActivityDate ? LastActivityDate : correctedDay;
                activitySearch = "";
                activityPillar = null;
                ShowPage("Activity", true);
                Notify(existing is null ? "Study session logged." : "Study session updated.");
                return null;
            }, startDate, width: 570);
    }

    private static void Populate(ComboBox box, IEnumerable<HistoryLink> links, Guid? priorId, string? priorTitle, string empty)
    {
        var choices = new List<HistoryLink> { new(null, empty) };
        choices.AddRange(links.OrderBy(link => link.Title));
        if (priorId is not null && choices.All(link => link.Id != priorId) && !string.IsNullOrWhiteSpace(priorTitle))
            choices.Add(new(priorId, priorTitle));
        box.ItemsSource = choices;
        box.SelectedItem = choices.FirstOrDefault(link => link.Id == priorId) ?? choices[0];
    }

    private static bool ParseLocal(DatePicker date, TextBox time, DateTimeOffset? original, out DateTimeOffset result)
    {
        result = default;
        if (date.SelectedDate is not { } selected ||
            !TimeOnly.TryParseExact(Clean(time), ["H:mm", "HH:mm", "H:mm:ss", "HH:mm:ss"], CultureInfo.InvariantCulture,
                DateTimeStyles.None, out var clockTime)) return false;
        var local = DateOnly.FromDateTime(selected).ToDateTime(clockTime, DateTimeKind.Unspecified);
        if (TimeZoneInfo.Local.IsInvalidTime(local)) return false;
        if (original is { } old && (old.LocalDateTime - local).TotalSeconds is >= 0 and < 1)
            result = old;
        else
            result = new DateTimeOffset(local, TimeZoneInfo.Local.GetUtcOffset(local));
        return true;
    }
}

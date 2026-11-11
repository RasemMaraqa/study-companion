using System.Diagnostics;
using System.Globalization;
using System.Media;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace StudyCompanion;

internal sealed partial class MainWindow
{
    private FocusClock? clock;
    private long lastCheckpoint;
    private bool warnedCheckpoint;
    private bool alerted;
    private bool offerBreak;
    private Stopwatch? breakClock;
    private int breakMinutes;
    private string lastFinish = "";
    private TextBlock? timerDigits;
    private TextBlock? timerCaption;
    private TextBlock? timerSpent;
    private ProgressBar? timerProgress;
    private Button? continueButton;
    private Button? endBreakButton;

    private void OpenFocus(Guid? pillar = null, Guid? task = null)
    {
        if (pillar is not null && clock is null && Data.Pending is null)
        {
            offerBreak = false;
            focusPillar = pillar;
            focusTask = task;
            focusResource = null;
        }
        ShowPage("Focus timer");
    }

    private void Recover() => ShowPage("Focus timer");

    private FrameworkElement BuildFocus()
    {
        timerDigits = timerCaption = timerSpent = null;
        timerProgress = null;
        continueButton = endBreakButton = null;
        var body = Heading("FOCUS STUDIO", "Focus timer", "Set an intention and give one pillar your attention.");
        if (clock is not null)
        {
            body.Children.Add(ActiveFocus(clock));
            return body;
        }
        if (Data.Pending is { } pending)
        {
            body.Children.Add(RecoveryCard(pending));
            return body;
        }
        if (breakClock is not null)
        {
            body.Children.Add(BreakCard());
            return body;
        }
        if (offerBreak)
        {
            body.Children.Add(Card(Vertical(Overline("SESSION SAVED"), Gap(5), Head(lastFinish, 25), Gap(4),
                Text("Take a short break before your next session.", 14, Muted), Gap(16),
                Actions(Button($"Start {Data.Settings.BreakMinutes}-minute break", StartBreak, true),
                    Button("New session", () => { offerBreak = false; ShowPage("Focus timer"); }),
                    Button("View activity", () => ShowPage("Activity")))), PaleGreen));
            return body;
        }
        var available = Data.Pillars.Where(p => !p.Archived).OrderBy(p => p.Name).ToList();
        if (available.Count == 0)
        {
            var create = Button("Create your first pillar", () => EditPillar(null, p => OpenFocus(p.Id)), true);
            FocusWhenShown(create);
            body.Children.Add(Card(Vertical(Overline("FIRST SESSION"), Gap(5), Head("Give your learning a home", 25), Gap(5),
                Text("A pillar brings together a subject’s tasks, resources, files, and focus history. Try a subject you’re already studying.", 14, Muted),
                Gap(17), Actions(create))));
            return body;
        }

        var search = Input();
        var selected = available.FirstOrDefault(p => p.Id == focusPillar);
        var pillars = Choices(available, selected);
        var mode = Choices(new[] { "Stopwatch", "Countdown", "Daily Target" }, "Stopwatch");
        var minutes = Input(Data.Settings.FocusMinutes.ToString(CultureInfo.CurrentCulture));
        var minutesField = Field("Countdown minutes", minutes);
        var intention = Input();
        var tasks = new ComboBox();
        var resources = new ComboBox();
        var modeHint = Text("", 13, Muted);
        var error = Text("", 13, Rust);
        var start = Button("Start session", () =>
        {
            if (pillars.SelectedItem is not Pillar pillar) { error.Text = "Select a learning pillar."; return; }
            var selectedMode = (FocusMode)mode.SelectedIndex;
            var target = 0;
            if (selectedMode == FocusMode.Countdown && !ReadInt(minutes, 1, 1440, out target))
            { error.Text = "Enter a countdown from 1 to 1,440 minutes."; return; }
            if (selectedMode == FocusMode.DailyTarget)
            {
                target = DailyRemaining();
                if (target <= 0) { error.Text = "Today’s study target is already met."; return; }
            }
            var task = (tasks.SelectedItem as Pick<StudyTask>)?.Value;
            var resource = (resources.SelectedItem as Pick<Resource>)?.Value;
            var now = DateTimeOffset.Now;
            var session = new Session(Guid.NewGuid(), pillar.Id, now, now, Clean(intention), task?.Id, task?.Title ?? "",
                resource?.Id, resource?.Title ?? "", [], "Timer");
            var pendingSession = new PendingSession(session, selectedMode, target, false);
            if (!Save(Data with { Pending = pendingSession })) return;
            clock = new FocusClock(pendingSession);
            alerted = false;
            lastCheckpoint = Stopwatch.GetTimestamp();
            clock.Resume();
            ShowPage("Focus timer");
        }, true);
        start.HorizontalAlignment = HorizontalAlignment.Left;

        void UpdateMode()
        {
            minutesField.Visibility = mode.SelectedIndex == 1 ? Visibility.Visible : Visibility.Collapsed;
            var remaining = DailyRemaining();
            modeHint.Text = mode.SelectedIndex switch
            {
                1 => "At zero, finish the session or keep studying.",
                2 when remaining > 0 => $"{remaining} minute{(remaining == 1 ? "" : "s")} left toward today’s target.",
                2 when Data.Settings.DayMinutes[StudyCalendar.DayIndex(StudyCalendar.Today)] == 0 =>
                    "No study time is scheduled for today.",
                2 => "Today’s study target is already met.",
                _ => "Count up until you’re ready to finish."
            };
            start.IsEnabled = pillars.SelectedItem is Pillar && (mode.SelectedIndex != 2 || remaining > 0);
        }
        void UpdateLinks()
        {
            focusPillar = (pillars.SelectedItem as Pillar)?.Id;
            SetPicks(tasks, Data.Tasks.Where(t => t.PillarId == focusPillar && t.Status != TaskStatus.Completed),
                t => t.Id == focusTask, "No task");
            SetPicks(resources, Data.Resources.Where(r => r.PillarId == focusPillar),
                r => r.Id == focusResource, "No resource");
            UpdateMode();
        }
        search.TextChanged += (_, _) =>
        {
            var prior = (pillars.SelectedItem as Pillar)?.Id;
            var query = Clean(search);
            var matches = available.Where(p => Contains(p.Name, query) || Contains(p.Description, query)).ToList();
            pillars.ItemsSource = matches;
            pillars.SelectedItem = matches.FirstOrDefault(p => p.Id == prior) ?? (matches.Count == 1 ? matches[0] : null);
        };
        pillars.SelectionChanged += (_, _) => UpdateLinks();
        mode.SelectionChanged += (_, _) => UpdateMode();
        UpdateLinks();
        FocusWhenShown(focusTask is not null && selected is not null ? start : search);

        var fields = Vertical(Head("Set up your session"), Gap(14), Field("Find a pillar by name or description", search),
            Field("Learning pillar", pillars), Field("Session intention (optional)", intention),
            Columns(Field("Task (optional)", tasks), Field("Resource (optional)", resources)),
            Field("Timer mode", mode), minutesField, modeHint, Gap(13), error, start);
        var tips = Vertical(Overline("SESSION GUIDE"), Gap(8), Head("One thing at a time", 22), Gap(7),
            Text("Pick a small, clear intention, such as “outline the memory chapter” or “solve two practice problems.”", 14, Muted),
            Gap(17), LineRule(), Gap(14), Text("Your session is checkpointed as you study. You can move around the app while the timer runs.", 13, Muted));
        var tipsCard = Card(tips, PaleGreen);
        tipsCard.VerticalAlignment = VerticalAlignment.Top;
        body.Children.Add(Columns(Card(fields), tipsCard, 2, 1));
        return body;
    }

    private FrameworkElement ActiveFocus(FocusClock active)
    {
        var session = active.Session;
        var pillar = Data.Pillars.First(p => p.Id == session.PillarId);
        timerDigits = Text("00:00:00", 64, White, FontWeights.SemiBold);
        timerDigits.FontFamily = new FontFamily("Consolas");
        timerDigits.HorizontalAlignment = HorizontalAlignment.Center;
        timerCaption = Overline("", Orange);
        timerCaption.HorizontalAlignment = HorizontalAlignment.Center;
        timerSpent = Text("", 14, Paint("#DCE7CF"));
        timerSpent.HorizontalAlignment = HorizontalAlignment.Center;
        timerProgress = new ProgressBar { Height = 6, Maximum = 1, Foreground = Orange,
            Background = Paint("#526352"), BorderThickness = new Thickness(0), Width = 230 };
        continueButton = Button("Keep studying", () =>
        {
            active.KeepStudying();
            Checkpoint(showError: true);
            ShowPage("Focus timer");
        });
        var pause = Button(active.Running ? "Pause" : "Resume", () =>
        {
            if (active.Running) active.Pause();
            else active.Resume();
            Checkpoint(showError: true);
            ShowPage("Focus timer");
        });
        FocusWhenShown(pause);
        var controls = Actions(pause, Button("Finish session", () =>
        {
            var sessionToSave = active.Snapshot().Session;
            var now = DateTimeOffset.Now;
            Finish(sessionToSave with { End = now > sessionToSave.End ? now : sessionToSave.End });
        }, true), continueButton);
        controls.HorizontalAlignment = HorizontalAlignment.Center;
        var timerCard = Card(Vertical(Gap(22), timerCaption, Gap(9), timerDigits, Gap(8), timerSpent, Gap(13), timerProgress,
            Gap(25), controls, Gap(16)), Paint("#303F32"));
        var details = Vertical(Overline("NOW STUDYING"), Gap(8), Head(pillar.Name, 23), Gap(5),
            Text(pillar.Description, 13, Muted), Gap(14), LineRule(), Gap(13),
            Text(session.Intention.Length == 0 ? "No intention set" : session.Intention, 14, Ink, FontWeights.SemiBold),
            Gap(10), Text(LinkSummary(session), 13, Muted));
        return Columns(timerCard, Card(details, PaleGreen), 2, 1);
    }

    private FrameworkElement RecoveryCard(PendingSession pending)
    {
        var session = pending.Session;
        var save = Button("Save recovered time", () => Finish(session with { Source = "Recovered" }));
        save.IsEnabled = session.Seconds > 0;
        var resume = Button("Resume session", () =>
        {
            clock = new FocusClock(pending);
            alerted = pending.Continuing || session.Seconds >= pending.TargetMinutes * 60d && pending.TargetMinutes > 0;
            clock.Resume();
            lastCheckpoint = Stopwatch.GetTimestamp();
            ShowPage("Focus timer");
        }, true);
        FocusWhenShown(resume);
        var options = Actions(resume, save, Button("Discard session", () =>
        {
            if (!Confirm("Discard recovered session?", "Discard the saved time from this unfinished session?")) return;
            if (Save(Data with { Pending = null })) ShowPage("Focus timer");
        }));
        return Card(Vertical(Overline("SESSION RECOVERY"), Gap(7), Head("Pick up where you left off", 26), Gap(5),
            Text($"{Data.PillarName(session.PillarId)}  ·  {StudyCalendar.Clock(session.Seconds)} saved", 15, Green, FontWeights.SemiBold),
            Gap(8), Text("Your active time was saved at the last checkpoint. Time spent away is excluded.", 14, Muted),
            Gap(18), options), PaleGreen);
    }

    private void Finish(Session session)
    {
        if (session.Seconds <= 0) { Notify("Study for a moment before saving the session."); return; }
        if (!Save(Data with { Sessions = [.. Data.Sessions, session], Pending = null })) return;
        clock = null;
        offerBreak = true;
        lastFinish = $"{StudyCalendar.Duration(session.Seconds)} logged for {Data.PillarName(session.PillarId)}";
        activityDay = StudyCalendar.Today;
        ShowPage("Focus timer");
    }

    private void StartBreak()
    {
        breakMinutes = Data.Settings.BreakMinutes;
        breakClock = Stopwatch.StartNew();
        ShowPage("Focus timer");
    }

    private FrameworkElement BreakCard()
    {
        timerDigits = Text("00:00:00", 62, White, FontWeights.SemiBold);
        timerDigits.FontFamily = new FontFamily("Consolas");
        timerCaption = Overline("BREAK TIME", Orange);
        timerSpent = Text("Take a breath, stretch, or get some water.", 14, White);
        endBreakButton = Button("End break", () =>
        {
            breakClock = null;
            offerBreak = false;
            ShowPage("Focus timer");
        }, true);
        return Card(Vertical(timerCaption, Gap(10), timerDigits, Gap(8), timerSpent, Gap(17), Actions(endBreakButton)),
            Paint("#303F32"), 28);
    }

    private int DailyRemaining()
    {
        var today = StudyCalendar.Today;
        return Math.Max(0, (int)Math.Ceiling(Data.Settings.DayMinutes[StudyCalendar.DayIndex(today)] -
            StudyCalendar.DayTotal(Data.Sessions, today) / 60));
    }

    private bool Checkpoint(bool showError = false)
    {
        if (clock is null) return true;
        lastCheckpoint = Stopwatch.GetTimestamp();
        var next = Data with { Pending = clock.Snapshot() };
        if (showError) return Save(next);
        try
        {
            store.Save(next);
            warnedCheckpoint = false;
            return true;
        }
        catch (Exception)
        {
            if (!warnedCheckpoint) Notify("Timer checkpoint could not be saved. Study time is still running.");
            warnedCheckpoint = true;
            return false;
        }
    }

    private void Tick()
    {
        if (StudyCalendar.Today != renderedDay)
        {
            renderedDay = StudyCalendar.Today;
            localDate.Text = renderedDay.ToString("ddd, dd MMM yyyy", CultureInfo.CurrentCulture);
            if (currentPage == "Dashboard") ShowPage(currentPage, keepScroll: true);
        }
        if (clock is { } active)
        {
            if (active.Running && Stopwatch.GetElapsedTime(lastCheckpoint) >= TimeSpan.FromSeconds(5)) Checkpoint();
            if (!alerted && active.Mode != FocusMode.Stopwatch && active.Seconds >= active.TargetMinutes * 60d)
            {
                alerted = true;
                if (Data.Settings.Alerts) SystemSounds.Exclamation.Play();
                if (currentPage != "Focus timer") Notify("Focus target reached. Open the timer to finish or keep studying.");
            }
        }
        if (breakClock is { IsRunning: true } takingBreak && takingBreak.Elapsed.TotalMinutes >= breakMinutes)
        {
            takingBreak.Stop();
            if (Data.Settings.Alerts) SystemSounds.Asterisk.Play();
            if (currentPage != "Focus timer") Notify("Your break is complete.");
        }
        UpdateTimerUI();
    }

    private void UpdateTimerUI()
    {
        if (clock is { } active)
        {
            var seconds = active.Seconds;
            var target = active.TargetMinutes * 60d;
            var countingDown = active.Mode != FocusMode.Stopwatch && !active.Continuing;
            var reached = countingDown && seconds >= target;
            railStatus.Text = $"{(active.Running ? "Studying" : "Paused")}  ·  {StudyCalendar.Clock(seconds)}";
            railFocus.Content = "Return to focus  →";
            if (currentPage != "Focus timer" || timerDigits is null) return;
            timerDigits.Text = StudyCalendar.Clock(countingDown ? Math.Ceiling(Math.Max(0, target - seconds)) : seconds);
            timerCaption!.Text = reached ? (active.Running ? "TARGET REACHED" : "TARGET REACHED · PAUSED") :
                !active.Running ? "PAUSED" : active.Mode switch
            {
                FocusMode.DailyTarget when countingDown => "DAILY TARGET",
                FocusMode.Countdown when countingDown => "COUNTDOWN",
                _ => "FOCUS IN PROGRESS"
            };
            timerSpent!.Text = reached ? $"{StudyCalendar.Clock(seconds)} studied · Finish or keep studying" :
                countingDown ? $"{StudyCalendar.Clock(seconds)} studied" : "Active study time";
            timerProgress!.Visibility = countingDown ? Visibility.Visible : Visibility.Hidden;
            timerProgress.Value = target > 0 ? Math.Clamp(seconds / target, 0, 1) : 0;
            continueButton!.Visibility = reached ? Visibility.Visible : Visibility.Collapsed;
        }
        else if (breakClock is { } takingBreak)
        {
            var remaining = Math.Ceiling(Math.Max(0, breakMinutes * 60d - takingBreak.Elapsed.TotalSeconds));
            var done = !takingBreak.IsRunning;
            railFocus.Content = "Return to break  →";
            railStatus.Text = done ? "Break complete" : $"On break  ·  {StudyCalendar.Clock(remaining)}";
            if (currentPage != "Focus timer" || timerDigits is null) return;
            timerDigits.Text = StudyCalendar.Clock(remaining);
            timerCaption!.Text = done ? "BREAK COMPLETE" : "BREAK TIME";
            endBreakButton!.Content = done ? "Done" : "End break";
        }
        else
        {
            railFocus.Content = Data.Pending is null ? "Focus timer" : "Recover focus  →";
            railStatus.Text = Data.Pending is null ? "Ready when you are" : "Saved session available";
        }
    }

    private sealed record Pick<T>(string Title, T? Value) where T : class
    {
        public override string ToString() => Title;
    }

    private static void SetPicks<T>(ComboBox box, IEnumerable<T> values, Func<T, bool> selected, string empty) where T : class
    {
        var options = new List<Pick<T>> { new(empty, null) };
        options.AddRange(values.Select(item => new Pick<T>(item.ToString()!, item)));
        box.ItemsSource = options;
        box.SelectedItem = options.FirstOrDefault(p => p.Value is { } value && selected(value)) ?? options[0];
    }

    private static bool ReadInt(TextBox box, int min, int max, out int value) =>
        int.TryParse(Clean(box), NumberStyles.None, CultureInfo.CurrentCulture, out value) && value >= min && value <= max;

    private static bool Contains(string value, string query) => value.Contains(query, StringComparison.CurrentCultureIgnoreCase);

    private string LinkSummary(Session session)
    {
        var task = Data.TaskName(session);
        var resource = Data.ResourceName(session);
        return string.Join("  ·  ", new[] { task.Length > 0 ? "Task: " + task : "",
            resource.Length > 0 ? "Resource: " + resource : "" }.Where(s => s.Length > 0));
    }
}

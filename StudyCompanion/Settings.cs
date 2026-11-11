using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using Microsoft.Win32;

namespace StudyCompanion;

internal sealed partial class MainWindow
{
    private static readonly string[] DayNames = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

    private FrameworkElement BuildSettings()
    {
        var body = Heading("PREFERENCES & DATA", "Settings", "Make the timer and your study targets work for you.");
        var settings = Data.Settings;
        var focus = Input(settings.FocusMinutes.ToString(CultureInfo.CurrentCulture));
        var rest = Input(settings.BreakMinutes.ToString(CultureInfo.CurrentCulture));
        var alerts = new CheckBox { Content = "Play an alert when a timer reaches zero", IsChecked = settings.Alerts, Padding = new Thickness(3, 0, 0, 0) };
        var timerSettings = Card(Vertical(Overline("TIMER"), Gap(5), Head("Focus & breaks"), Gap(13),
            Columns(Field("Default focus minutes", focus), Field("Default break minutes", rest)), alerts));
        var weeklyHours = Input((settings.WeeklyMinutes / 60m).ToString("0.######", CultureInfo.CurrentCulture));
        var days = settings.DayMinutes.Select(d => Input(d.ToString(CultureInfo.CurrentCulture))).ToArray();
        var allocation = Text("", 13, Muted);
        var error = Text("", 13, Rust);
        var previousWeekly = settings.WeeklyMinutes;
        var programmatic = false;

        bool ReadWeekly(out int minutes)
        {
            minutes = 0;
            if (!decimal.TryParse(Clean(weeklyHours), NumberStyles.AllowDecimalPoint, CultureInfo.CurrentCulture, out var hours) ||
                hours is < 0 or > 168) return false;
            minutes = (int)Math.Round(hours * 60, MidpointRounding.AwayFromZero);
            return true;
        }
        void UpdateAllocation()
        {
            if (programmatic) return;
            if (!ReadWeekly(out var weekly)) { allocation.Text = "Enter a weekly target from 0 to 168 hours."; return; }
            var sum = 0;
            foreach (var day in days)
            {
                if (!ReadInt(day, 0, 1440, out var minutes))
                {
                    allocation.Text = "Enter 0 to 1,440 minutes for each day.";
                    return;
                }
                sum += minutes;
            }
            allocation.Text = $"Daily targets add up to {StudyCalendar.Duration(sum * 60d)}. Weekly target is {StudyCalendar.Duration(weekly * 60d)}.";
        }
        void Distribute()
        {
            if (!ReadWeekly(out var weekly)) return;
            previousWeekly = weekly;
            programmatic = true;
            for (var i = 0; i < days.Length; i++)
                days[i].Text = (weekly / 7 + (i < weekly % 7 ? 1 : 0)).ToString(CultureInfo.CurrentCulture);
            programmatic = false;
            UpdateAllocation();
        }
        weeklyHours.TextChanged += (_, _) =>
        {
            if (ReadWeekly(out var weekly) && previousWeekly != weekly) Distribute();
            else UpdateAllocation();
        };
        foreach (var day in days) day.TextChanged += (_, _) => UpdateAllocation();
        UpdateAllocation();
        var targetFields = Vertical(Overline("STUDY TARGETS"), Gap(5), Head("Weekly plan"), Gap(7),
            Text("Changing the weekly hours divides the minutes across seven days. Adjust any daily target before saving.", 14, Muted),
            Gap(13), Field("Weekly study target (hours)", weeklyHours),
            Actions(Button("Distribute evenly", Distribute)), Gap(4));
        var dayFields = new UniformGrid { Columns = 7 };
        for (var i = 0; i < days.Length; i++)
        {
            var field = Field(DayNames[i][..3], days[i]);
            Label(days[i], DayNames[i] + " target in minutes");
            field.Margin = new Thickness(0, 0, i == days.Length - 1 ? 0 : 8, 0);
            dayFields.Children.Add(field);
        }
        targetFields.Children.Add(Overline("DAILY TARGETS IN MINUTES", Muted));
        targetFields.Children.Add(Gap(8));
        targetFields.Children.Add(dayFields);
        targetFields.Children.Add(allocation);
        var save = Button("Save settings", () =>
        {
            if (!ReadInt(focus, 1, 1440, out var focusMinutes) || !ReadInt(rest, 1, 1440, out var breakLength))
            { error.Text = "Enter focus and break durations from 1 to 1,440 minutes."; return; }
            if (!ReadWeekly(out var weekly))
            { error.Text = "Enter a weekly target from 0 to 168 hours."; return; }
            var daily = new int[7];
            for (var i = 0; i < daily.Length; i++)
                if (!ReadInt(days[i], 0, 1440, out daily[i]))
                { error.Text = $"Enter 0 to 1,440 minutes for {DayNames[i]}."; return; }
            if (!Save(Data with { Settings = new StudySettings(focusMinutes, breakLength, alerts.IsChecked == true, weekly, daily) })) return;
            error.Text = "";
            Notify("Settings saved.");
        }, true);

        var files = Card(Vertical(Overline("OFFLINE STORAGE"), Gap(5), Head("Backup & export"), Gap(7),
            Text("A backup includes pillars, tasks, resources, settings, session history, and any active checkpoint. Linked files stay in their original folders.", 14, Muted),
            Gap(13), Actions(Button("Create full backup", CreateBackup), Button("Restore backup", RestoreBackup),
                Button("Export history CSV", ExportHistory))));
        body.Children.Add(Vertical(timerSettings, Gap(14), Card(targetFields), Gap(9), error, Actions(save), Gap(10), files));
        return body;
    }

    private void CreateBackup()
    {
        var picker = new SaveFileDialog
        {
            Title = "Create Study Companion backup", Filter = "Study Companion backup (*.json)|*.json",
            FileName = $"Study Companion backup {StudyCalendar.Today:yyyy-MM-dd}.json", DefaultExt = ".json"
        };
        if (picker.ShowDialog(this) != true) return;
        FileOperation(() => store.Backup(picker.FileName, Data with { Pending = clock?.Snapshot() ?? Data.Pending }), "Backup saved.");
    }

    private void RestoreBackup()
    {
        var picker = new OpenFileDialog { Title = "Restore Study Companion backup", Filter = "Study Companion backup (*.json)|*.json" };
        if (picker.ShowDialog(this) != true) return;
        try
        {
            var snapshot = StudyStore.Read(picker.FileName);
            if (!Confirm("Restore backup?", "Replace your current pillars, tasks, resources, settings, and session history with this backup?")) return;
            if (!Save(snapshot)) return;
            clock = null;
            breakClock = null;
            offerBreak = false;
            workspacePillar = roadmapPillar = focusPillar = focusTask = focusResource = activityPillar = null;
            showCompleted = showArchived = false;
            activityDay = StudyCalendar.Today;
            activitySearch = "";
            ShowPage(snapshot.Pending is null ? "Dashboard" : "Focus timer");
            Notify("Backup restored.");
        }
        catch (Exception ex) { FileError(ex); }
    }

    private void ExportHistory()
    {
        var picker = new SaveFileDialog
        {
            Title = "Export study history", Filter = "CSV file (*.csv)|*.csv",
            FileName = $"Study history {StudyCalendar.Today:yyyy-MM-dd}.csv", DefaultExt = ".csv"
        };
        if (picker.ShowDialog(this) != true) return;
        FileOperation(() => store.Export(picker.FileName), "Study history exported.");
    }

    private void FileOperation(Action operation, string success)
    {
        try { operation(); Notify(success); }
        catch (Exception ex) { FileError(ex); }
    }

    private void FileError(Exception ex) =>
        MessageBox.Show(this, $"The file operation could not be completed.\n\n{ex.Message}", Title,
            MessageBoxButton.OK, MessageBoxImage.Error);
}

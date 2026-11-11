using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace StudyCompanion;

internal enum Priority { Low, Normal, High }
internal enum TaskStatus { ToDo, InProgress, Completed }
internal enum ResourceKind { Book, Course, Project, Other }
internal enum FocusMode { Stopwatch, Countdown, DailyTarget }

internal sealed record Pillar(Guid Id, string Name, string Description, int Color, string Folder = "", bool Archived = false)
{
    public override string ToString() => Name;
}

internal sealed record StudyTask(Guid Id, Guid PillarId, string Title, string Description, string Notes,
    Priority Priority, TaskStatus Status, DateOnly? Due)
{
    public override string ToString() => Title;
}

internal sealed record Resource(Guid Id, Guid PillarId, string Title, ResourceKind Kind, string Description,
    string Link, int Completion)
{
    public override string ToString() => Title;
}

internal sealed record StudySettings(int FocusMinutes, int BreakMinutes, bool Alerts, int WeeklyMinutes, int[] DayMinutes)
{
    public static StudySettings Default => new(25, 5, true, 420, [60, 60, 60, 60, 60, 60, 60]);
}

internal sealed record ActiveSpan(DateTimeOffset Start, DateTimeOffset End, double Seconds);

internal sealed record Session(Guid Id, Guid PillarId, DateTimeOffset Start, DateTimeOffset End, string Intention,
    Guid? TaskId, string TaskTitle, Guid? ResourceId, string ResourceTitle, List<ActiveSpan> Spans, string Source)
{
    [JsonIgnore]
    public double Seconds => Spans.Sum(span => span.Seconds);
}

internal sealed record PendingSession(Session Session, FocusMode Mode, int TargetMinutes, bool Continuing);

internal sealed record StudyData(int Version, List<Pillar> Pillars, List<StudyTask> Tasks, List<Resource> Resources,
    List<Session> Sessions, StudySettings Settings, PendingSession? Pending)
{
    public static StudyData Empty => new(1, [], [], [], [], StudySettings.Default, null);

    public string PillarName(Guid id) => Pillars.First(p => p.Id == id).Name;
    public string TaskName(Session session) => Tasks.Find(t => t.Id == session.TaskId)?.Title ?? session.TaskTitle;
    public string ResourceName(Session session) => Resources.Find(r => r.Id == session.ResourceId)?.Title ?? session.ResourceTitle;
}

internal sealed class StudyStore
{
    private static readonly JsonSerializerOptions Json = new()
    {
        WriteIndented = true,
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        Converters = { new JsonStringEnumConverter(allowIntegerValues: false) }
    };

    private readonly string path;
    public StudyData Data { get; private set; }

    public StudyStore(string directory)
    {
        path = Path.Combine(directory, "study-data.json");
        Directory.CreateDirectory(directory);
        Data = File.Exists(path) ? Read(path) : StudyData.Empty;
    }

    public void Save(StudyData next)
    {
        Write(path, JsonSerializer.SerializeToUtf8Bytes(next, Json));
        Data = next;
    }

    public void Backup(string destination, StudyData snapshot)
    {
        if (string.Equals(Path.GetFullPath(destination), path, StringComparison.OrdinalIgnoreCase))
            throw new IOException("Choose a backup location outside the live data file.");
        Write(destination, JsonSerializer.SerializeToUtf8Bytes(snapshot, Json));
    }

    public void Export(string destination)
    {
        if (string.Equals(Path.GetFullPath(destination), path, StringComparison.OrdinalIgnoreCase))
            throw new IOException("Choose an export location outside the live data file.");
        var csv = new StringBuilder("Date,Pillar,Start,End,Active minutes,Intention,Task,Resource,Source\r\n");
        foreach (var session in Data.Sessions.OrderBy(s => s.Start))
        {
            string[] fields =
            [
                session.Start.ToLocalTime().ToString("yyyy-MM-dd", CultureInfo.InvariantCulture),
                Data.PillarName(session.PillarId),
                session.Start.ToLocalTime().ToString("O"),
                session.End.ToLocalTime().ToString("O"),
                (session.Seconds / 60).ToString("0.00", CultureInfo.InvariantCulture),
                session.Intention, Data.TaskName(session), Data.ResourceName(session), session.Source
            ];
            csv.AppendJoin(',', fields.Select(CsvCell)).Append("\r\n");
        }
        var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: true);
        Write(destination, [.. utf8.GetPreamble(), .. utf8.GetBytes(csv.ToString())]);
    }

    private static string CsvCell(string value)
    {
        var trimmed = value.TrimStart();
        if (value.Length > 0 && ("=+-@\t\r\n".Contains(value[0]) ||
            trimmed.Length > 0 && "=+-@".Contains(trimmed[0])))
            value = "'" + value;
        return "\"" + value.Replace("\"", "\"\"") + "\"";
    }

    public static StudyData Read(string source)
    {
        var data = JsonSerializer.Deserialize<StudyData>(File.ReadAllBytes(source), Json);
        if (data is null || data.Version != 1 || data.Pillars is null || data.Tasks is null || data.Resources is null ||
            data.Sessions is null || data.Settings is not { DayMinutes.Length: 7 } settings ||
            settings.FocusMinutes is < 1 or > 1440 || settings.BreakMinutes is < 1 or > 1440 ||
            settings.WeeklyMinutes is < 0 or > 10080 || settings.DayMinutes.Any(d => d is < 0 or > 1440))
            throw new InvalidDataException("This file is not a supported Study Companion backup.");

        static bool ValidId(Guid id) => id != Guid.Empty;
        static bool Unique(IEnumerable<Guid> ids) => ids.All(ValidId) && ids.Distinct().Count() == ids.Count();
        if (data.Pillars.Any(p => p is null || string.IsNullOrWhiteSpace(p.Name) || p.Description is null ||
                p.Folder is null || p.Color < 0) || !Unique(data.Pillars.Select(p => p.Id)))
            throw new InvalidDataException("The backup contains invalid pillars.");
        var pillarIds = data.Pillars.Select(p => p.Id).ToHashSet();
        if (data.Tasks.Any(t => t is null || !pillarIds.Contains(t.PillarId) || string.IsNullOrWhiteSpace(t.Title) ||
                t.Description is null || t.Notes is null) || !Unique(data.Tasks.Select(t => t.Id)) ||
            data.Resources.Any(r => r is null || !pillarIds.Contains(r.PillarId) || string.IsNullOrWhiteSpace(r.Title) ||
                r.Description is null || r.Link is null || r.Completion is < 0 or > 100) || !Unique(data.Resources.Select(r => r.Id)))
            throw new InvalidDataException("The backup contains invalid tasks or resources.");

        bool ValidSession(Session? s) => s is not null && ValidId(s.Id) && pillarIds.Contains(s.PillarId) &&
            s.Start.Year >= 1900 && s.End.Year <= 9998 && s.End >= s.Start && s.Intention is not null &&
            s.TaskTitle is not null && s.ResourceTitle is not null && !string.IsNullOrWhiteSpace(s.Source) &&
            s.Spans is not null && s.Spans.All(span => span is not null && span.Start >= s.Start && span.End <= s.End &&
                span.End > span.Start && span.Seconds > 0 && span.Seconds <= (span.End - span.Start).TotalSeconds + 0.001) &&
            s.Spans.Zip(s.Spans.Skip(1)).All(pair => pair.First.End <= pair.Second.Start);
        if (data.Sessions.Any(s => !ValidSession(s) || s.Seconds <= 0) || !Unique(data.Sessions.Select(s => s.Id)) ||
            data.Pending is { } pending && (!ValidSession(pending.Session) ||
                data.Sessions.Any(s => s.Id == pending.Session.Id) || pending.TargetMinutes is < 0 or > 1440 ||
                pending.Mode != FocusMode.Stopwatch && pending.TargetMinutes == 0))
            throw new InvalidDataException("The backup contains invalid study sessions.");
        return data;
    }

    private static void Write(string destination, byte[] contents)
    {
        var temporary = destination + "." + Guid.NewGuid().ToString("N") + ".tmp";
        try
        {
            using (var file = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write, FileShare.None))
            {
                file.Write(contents);
                file.Flush(flushToDisk: true);
            }
            File.Move(temporary, destination, overwrite: true);
        }
        finally
        {
            if (File.Exists(temporary)) File.Delete(temporary);
        }
    }
}

internal static class StudyCalendar
{
    public static DateOnly Today => DateOnly.FromDateTime(DateTime.Now);
    public static DateOnly Monday(DateOnly date) => date.AddDays(-DayIndex(date));
    public static int DayIndex(DateOnly date) => ((int)date.DayOfWeek + 6) % 7;
    public static DateTimeOffset Midnight(DateOnly date) => new(date.ToDateTime(TimeOnly.MinValue, DateTimeKind.Local));

    public static double Between(Session session, DateTimeOffset start, DateTimeOffset end) =>
        session.Spans.Sum(span =>
        {
            var from = span.Start > start ? span.Start : start;
            var to = span.End < end ? span.End : end;
            return to <= from ? 0 : span.Seconds * ((to - from) / (span.End - span.Start));
        });

    public static double DayTotal(IEnumerable<Session> sessions, DateOnly day) =>
        sessions.Sum(s => Between(s, Midnight(day), Midnight(day.AddDays(1))));

    public static string Duration(double seconds)
    {
        var whole = (long)Math.Floor(Math.Max(0, seconds));
        if (whole == 0) return "0m";
        if (whole < 60) return $"{whole}s";
        var minutes = whole / 60;
        return minutes < 60 ? $"{minutes}m" : $"{minutes / 60}h {minutes % 60:00}m";
    }

    public static string Clock(double seconds)
    {
        var whole = (long)Math.Max(0, seconds);
        return $"{whole / 3600:00}:{whole / 60 % 60:00}:{whole % 60:00}";
    }

}

internal sealed class FocusClock(PendingSession pending)
{
    private PendingSession checkpoint = pending;
    private readonly Stopwatch elapsed = new();
    private DateTimeOffset runStart;

    public FocusMode Mode => checkpoint.Mode;
    public int TargetMinutes => checkpoint.TargetMinutes;
    public bool Continuing => checkpoint.Continuing;
    public bool Running => elapsed.IsRunning;
    public double Seconds => checkpoint.Session.Seconds + elapsed.Elapsed.TotalSeconds;
    public Session Session => checkpoint.Session;

    public PendingSession Snapshot()
    {
        var duration = elapsed.Elapsed;
        if (duration == TimeSpan.Zero) return checkpoint;
        var runEnd = runStart + duration;
        return checkpoint with
        {
            Session = Session with
            {
                End = runEnd,
                Spans = [.. Session.Spans, new ActiveSpan(runStart, runEnd, duration.TotalSeconds)]
            }
        };
    }

    public void Resume()
    {
        if (Running) return;
        var now = DateTimeOffset.Now;
        runStart = now > Session.End ? now : Session.End;
        elapsed.Start();
    }

    public void Pause()
    {
        if (!Running) return;
        elapsed.Stop();
        checkpoint = Snapshot();
        elapsed.Reset();
    }

    public void KeepStudying() => checkpoint = checkpoint with { Continuing = true };
}

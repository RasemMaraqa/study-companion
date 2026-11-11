using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Win32;

namespace StudyCompanion;

internal sealed partial class MainWindow
{
    private bool showCompleted;
    private bool showArchived;

    private FrameworkElement BuildWorkspace()
    {
        var body = Heading("TASKS & FILES", "Workspace", "Keep each pillar’s next steps and local files together.");
        var pillars = Data.Pillars.Where(p => !p.Archived).OrderBy(p => p.Name).ToList();
        var selected = pillars.FirstOrDefault(p => p.Id == workspacePillar) ?? pillars.FirstOrDefault();
        if (selected is null)
        {
            body.Children.Add(EmptyPillarCard("Create a pillar to organize its tasks and files."));
            return body;
        }
        workspacePillar = selected.Id;
        var choices = Choices(pillars, selected, 230);
        Label(choices, "Workspace pillar");
        choices.SelectionChanged += (_, _) =>
        {
            workspacePillar = (choices.SelectedItem as Pillar)?.Id;
            ShowPage("Workspace");
        };
        var addTask = Button("Add task", () => EditTask(selected, null), true);
        body.Children.Add(Actions(choices, addTask));
        body.Children.Add(Gap(5));
        var panel = Vertical(Overline("TASK BOARD"), Gap(5), Head(selected.Name, 24), Gap(13));
        var view = Actions(Button("Active tasks", () => { showCompleted = false; ShowPage("Workspace", true); }, !showCompleted),
            Button("Completed tasks", () => { showCompleted = true; ShowPage("Workspace", true); }, showCompleted));
        panel.Children.Add(view);
        panel.Children.Add(Gap(4));
        var tasks = Data.Tasks.Where(t => t.PillarId == selected.Id && (t.Status == TaskStatus.Completed) == showCompleted)
            .OrderBy(t => t.Due ?? DateOnly.MaxValue).ThenByDescending(t => t.Priority).ThenBy(t => t.Title).ToList();
        if (tasks.Count == 0) panel.Children.Add(Text(showCompleted ? "Completed tasks will appear here." :
            "Add a task to give this pillar a clear next step.", 14, Muted));
        foreach (var task in tasks)
        {
            panel.Children.Add(LineRule());
            panel.Children.Add(Gap(11));
            panel.Children.Add(Head(task.Title, 16));
            panel.Children.Add(Gap(5));
            panel.Children.Add(Actions(Badge(StatusName(task.Status)), Badge($"{task.Priority} priority", Paper, Muted), DueBadge(task.Due)));
            if (!string.IsNullOrWhiteSpace(task.Description))
                panel.Children.Add(Vertical(Text(task.Description, 13, Muted), Gap(7)));
            if (!string.IsNullOrWhiteSpace(task.Notes))
                panel.Children.Add(Vertical(Text("Notes · " + task.Notes, 13, Muted), Gap(7)));
            var statusButton = task.Status == TaskStatus.Completed ? "Reopen" : "Complete";
            var taskActions = Actions(Button(statusButton, () => ChangeStatus(task,
                    task.Status == TaskStatus.Completed ? TaskStatus.ToDo : TaskStatus.Completed)),
                Button("Edit", () => EditTask(selected, task)),
                Button("Remove", () => RemoveTask(task)));
            if (!showCompleted)
            {
                var focus = Button("Focus on task", () => OpenFocus(selected.Id, task.Id));
                focus.Margin = new Thickness(0, 0, 8, 7);
                taskActions.Children.Insert(0, focus);
            }
            panel.Children.Add(taskActions);
            panel.Children.Add(Gap(6));
        }
        var folder = BuildFolder(selected);
        folder.VerticalAlignment = VerticalAlignment.Top;
        body.Children.Add(Columns(Card(panel), folder, 2.1, 1));
        return body;
    }

    private Border EmptyPillarCard(string description) => Card(Vertical(Head("Start with a pillar"), Gap(5),
        Text(description, 14, Muted), Gap(14), Actions(
            Button("Add pillar", () => EditPillar(null, pillar =>
            {
                workspacePillar = roadmapPillar = pillar.Id;
                showArchived = false;
                ShowPage(currentPage);
            }), true), Button("Open Roadmap", () => ShowPage("Roadmap")))));

    private static string StatusName(TaskStatus status) => status switch
    {
        TaskStatus.InProgress => "In progress",
        TaskStatus.Completed => "Completed",
        _ => "To do"
    };

    private static Border DueBadge(DateOnly? due)
    {
        if (due is not { } date) return Badge("No due date", Paper, Muted);
        var label = date.ToString("dd MMM yyyy", CultureInfo.CurrentCulture);
        if (date < StudyCalendar.Today) return Badge($"Overdue · {label}", PaleOrange, Rust);
        if (date == StudyCalendar.Today) return Badge("Due today", PaleOrange, Rust);
        return Badge("Due " + label, Paper, Muted);
    }

    private void EditTask(Pillar pillar, StudyTask? existing)
    {
        var title = Input(existing?.Title ?? "");
        var description = Input(existing?.Description ?? "", multiline: true);
        var notes = Input(existing?.Notes ?? "", multiline: true);
        var priority = Choices(Enum.GetValues<Priority>(), existing?.Priority ?? Priority.Normal);
        var statuses = Enum.GetValues<TaskStatus>().Select(s => new Pick<TaskStatusOption>(StatusName(s), new(s))).ToList();
        var status = Choices(statuses, statuses.First(s => s.Value!.Status == (existing?.Status ?? TaskStatus.ToDo)));
        var due = new DatePicker { SelectedDate = existing?.Due?.ToDateTime(TimeOnly.MinValue) };
        Form(existing is null ? "Add task" : "Edit task", pillar.Name,
            Vertical(Field("Title", title), Field("Description", description), Field("Notes", notes),
                Columns(Field("Priority", priority), Field("Status", status)), Field("Due date (optional)", due)),
            "Save task", () =>
            {
                if (Clean(title).Length == 0) return "Enter a task title.";
                if (!string.IsNullOrWhiteSpace(due.Text) && due.SelectedDate is null) return "Choose a valid due date.";
                var task = new StudyTask(existing?.Id ?? Guid.NewGuid(), pillar.Id, Clean(title), Clean(description), Clean(notes),
                    (Priority)priority.SelectedItem, ((Pick<TaskStatusOption>)status.SelectedItem).Value!.Status,
                    due.SelectedDate is { } date ? DateOnly.FromDateTime(date) : null);
                var tasks = Data.Tasks.ToList();
                SetItem(tasks, t => t.Id == task.Id, task);
                if (!Save(Data with { Tasks = tasks })) return "The task could not be saved.";
                showCompleted = task.Status == TaskStatus.Completed;
                ShowPage("Workspace", true);
                Notify("Task saved.");
                return null;
            }, title);
    }

    private sealed record TaskStatusOption(TaskStatus Status);

    private void ChangeStatus(StudyTask task, TaskStatus status)
    {
        if (Save(Data with { Tasks = Data.Tasks.Select(t => t.Id == task.Id ? t with { Status = status } : t).ToList() }))
        {
            ShowPage("Workspace", true);
            Notify(status == TaskStatus.Completed ? "Task completed." : "Task reopened.");
        }
    }

    private void RemoveTask(StudyTask task)
    {
        if (Confirm("Remove task?", $"Remove “{task.Title}” from this pillar?") &&
            Save(Data with { Tasks = Data.Tasks.Where(t => t.Id != task.Id).ToList() }))
        {
            ShowPage("Workspace", true);
            Notify("Task removed.");
        }
    }

    private Border BuildFolder(Pillar pillar)
    {
        var linked = pillar.Folder.Length > 0;
        var exists = linked && Directory.Exists(pillar.Folder);
        var content = Vertical(Overline("LOCAL FILES"), Gap(5), Head("Linked folder"), Gap(7),
            Text(linked ? pillar.Folder : "Link an existing folder for this pillar’s study files.", 13, Muted), Gap(10));
        if (linked) content.Children.Add(Badge(exists ? "Folder available" : "Folder unavailable", exists ? PaleGreen : PaleOrange, exists ? Green : Rust));
        content.Children.Add(Gap(12));
        var buttons = Actions(Button(linked ? "Relink folder" : "Link folder", () => LinkFolder(pillar), !exists));
        if (linked)
        {
            AddAction(buttons, Button("Open folder", () => OpenFolder(pillar, false)));
            AddAction(buttons, Button("Open a file", () => OpenFolder(pillar, true)));
        }
        content.Children.Add(buttons);
        return Card(content, PaleGreen);
    }

    private void LinkFolder(Pillar pillar)
    {
        var picker = new OpenFolderDialog { Title = $"Link a folder for {pillar.Name}" };
        if (Directory.Exists(pillar.Folder)) picker.InitialDirectory = pillar.Folder;
        if (picker.ShowDialog(this) != true) return;
        SavePillar(pillar with { Folder = picker.FolderName }, "Workspace", "Folder linked.");
    }

    private void OpenFolder(Pillar pillar, bool pickFile)
    {
        if (!Directory.Exists(pillar.Folder))
        {
            if (Confirm("Folder unavailable", "This folder has moved or is unavailable. Link a new folder?")) LinkFolder(pillar);
            return;
        }
        if (!pickFile) { ShellOpen(pillar.Folder); return; }
        var picker = new OpenFileDialog { Title = "Open a study file", InitialDirectory = pillar.Folder };
        if (picker.ShowDialog(this) == true) ShellOpen(picker.FileName);
    }

    private void ShellOpen(string path)
    {
        try { Process.Start(new ProcessStartInfo(path) { UseShellExecute = true }); }
        catch (Exception ex)
        {
            MessageBox.Show(this, $"Windows could not open this item.\n\n{ex.Message}", Title,
                MessageBoxButton.OK, MessageBoxImage.Error);
        }
    }

    private FrameworkElement BuildRoadmap()
    {
        var body = Heading("SUBJECTS & RESOURCES", "Roadmap", "Build a library around the subjects you want to learn.");
        body.Children.Add(Actions(Button("Add pillar", () => EditPillar(null, pillar =>
        {
            roadmapPillar = pillar.Id;
            showArchived = false;
            ShowPage("Roadmap");
            Notify("Pillar created.");
        }), true), Button("Active pillars", () => { showArchived = false; ShowPage("Roadmap"); }, !showArchived),
            Button("Archived pillars", () => { showArchived = true; ShowPage("Roadmap"); }, showArchived)));
        body.Children.Add(Gap(7));
        var pillars = Data.Pillars.Where(p => p.Archived == showArchived).OrderBy(p => p.Name).ToList();
        if (pillars.Count == 0)
        {
            body.Children.Add(Card(Vertical(Head(showArchived ? "No archived pillars" : "Your subjects start here"),
                Gap(5), Text(showArchived ? "Archived subjects can be restored from this view." :
                    "Add a pillar for a subject, then collect its books, courses, and projects here.", 14, Muted))));
            return body;
        }
        var selected = pillars.FirstOrDefault(p => p.Id == roadmapPillar) ?? pillars[0];
        roadmapPillar = selected.Id;
        var subjects = Vertical(Overline(showArchived ? "ARCHIVED" : "ACTIVE PILLARS"), Gap(11));
        foreach (var pillar in pillars)
        {
            var seconds = Data.Sessions.Where(s => s.PillarId == pillar.Id).Sum(s => s.Seconds);
            var count = Data.Resources.Count(r => r.PillarId == pillar.Id);
            var button = Button(pillar.Name, () => { roadmapPillar = pillar.Id; ShowPage("Roadmap", true); });
            button.Content = Vertical(Columns(Dot(ColorFor(pillar)), Text(pillar.Name, 14, Ink, FontWeights.SemiBold), 0.13, 1),
                Gap(3), Text($"{count} resource{(count == 1 ? "" : "s")} · {StudyCalendar.Duration(seconds)} studied", 12, Muted));
            button.Background = pillar.Id == selected.Id ? PaleGreen : White;
            button.HorizontalContentAlignment = HorizontalAlignment.Left;
            subjects.Children.Add(button);
            subjects.Children.Add(Gap(6));
        }
        var details = Vertical(Overline(selected.Archived ? "ARCHIVED PILLAR" : "LEARNING PILLAR"),
            Gap(6), Head(selected.Name, 25), Gap(5), Text(selected.Description, 14, Muted), Gap(13));
        if (selected.Archived)
            details.Children.Add(Actions(Button("Restore pillar", () =>
            {
                showArchived = false;
                if (!SavePillar(selected with { Archived = false }, "Roadmap", "Pillar restored.")) showArchived = true;
            }, true)));
        else
            details.Children.Add(Actions(Button("Add resource", () => EditResource(selected, null), true),
                Button("Edit pillar", () => EditPillar(selected, _ => ShowPage("Roadmap", true))),
                Button("Archive pillar", () =>
                {
                    if (clock?.Session.PillarId == selected.Id || Data.Pending?.Session.PillarId == selected.Id)
                    { Notify("Finish or discard this pillar’s focus session before archiving."); return; }
                    if (Confirm("Archive pillar?", $"Archive “{selected.Name}”? Its tasks, resources, and history will be kept."))
                        SavePillar(selected with { Archived = true }, "Roadmap", "Pillar archived.");
                })));
        details.Children.Add(Vertical(Gap(8), LineRule(), Gap(13), Head("Resources", 18), Gap(9)));
        var resources = Data.Resources.Where(r => r.PillarId == selected.Id).OrderBy(r => r.Title).ToList();
        if (resources.Count == 0) details.Children.Add(Text("This pillar has no resources yet.", 14, Muted));
        foreach (var resource in resources)
        {
            details.Children.Add(Split(Head(resource.Title, 16), Badge(resource.Kind.ToString(), Paper, Muted)));
            if (resource.Description.Length > 0) details.Children.Add(Vertical(Gap(3), Text(resource.Description, 13, Muted)));
            details.Children.Add(Vertical(Gap(6), Text($"{resource.Completion}% complete", 12, Muted), Gap(5),
                Meter(resource.Completion / 100d, ColorFor(selected)), Gap(7)));
            var buttons = Actions();
            if (resource.Link.Length > 0)
                AddAction(buttons, Button("Open resource", () =>
                {
                    if (AllowedLink(resource.Link)) ShellOpen(resource.Link);
                    else Notify("This resource link is unavailable.");
                }));
            if (!selected.Archived)
            {
                AddAction(buttons, Button("Edit", () => EditResource(selected, resource)));
                AddAction(buttons, Button("Remove", () =>
                {
                    if (Confirm("Remove resource?", $"Remove “{resource.Title}” from this pillar?") &&
                        Save(Data with { Resources = Data.Resources.Where(r => r.Id != resource.Id).ToList() }))
                    {
                        ShowPage("Roadmap", true);
                        Notify("Resource removed.");
                    }
                }));
            }
            details.Children.Add(buttons);
            details.Children.Add(Vertical(Gap(7), LineRule(), Gap(11)));
        }
        var picker = Card(subjects, padding: 15);
        picker.VerticalAlignment = VerticalAlignment.Top;
        body.Children.Add(Columns(picker, Card(details), 1, 2.2));
        return body;
    }

    private void EditPillar(Pillar? existing, Action<Pillar> afterSave)
    {
        var name = Input(existing?.Name ?? "");
        var description = Input(existing?.Description ?? "", multiline: true);
        Form(existing is null ? "Add pillar" : "Edit pillar",
            "Use a subject name, such as Operating Systems or Organic Chemistry.",
            Vertical(Field("Pillar name", name), Field("Description", description)), "Save pillar", () =>
            {
                if (Clean(name).Length == 0) return "Enter a pillar name.";
                if (Data.Pillars.Any(p => p.Id != existing?.Id && p.Name.Equals(Clean(name), StringComparison.CurrentCultureIgnoreCase)))
                    return "A pillar already uses this name.";
                var pillar = new Pillar(existing?.Id ?? Guid.NewGuid(), Clean(name), Clean(description),
                    existing?.Color ?? Data.Pillars.Count, existing?.Folder ?? "", existing?.Archived ?? false);
                var pillars = Data.Pillars.ToList();
                SetItem(pillars, p => p.Id == pillar.Id, pillar);
                if (!Save(Data with { Pillars = pillars })) return "The pillar could not be saved.";
                afterSave(pillar);
                return null;
            }, name);
    }

    private bool SavePillar(Pillar pillar, string page, string notice)
    {
        var pillars = Data.Pillars.ToList();
        SetItem(pillars, p => p.Id == pillar.Id, pillar);
        if (!Save(Data with { Pillars = pillars })) return false;
        ShowPage(page, true);
        Notify(notice);
        return true;
    }

    private void EditResource(Pillar pillar, Resource? existing)
    {
        var title = Input(existing?.Title ?? "");
        var description = Input(existing?.Description ?? "", multiline: true);
        var kind = Choices(Enum.GetValues<ResourceKind>(), existing?.Kind ?? ResourceKind.Book);
        var link = Input(existing?.Link ?? "");
        var completion = Input((existing?.Completion ?? 0).ToString(CultureInfo.CurrentCulture));
        Form(existing is null ? "Add resource" : "Edit resource", pillar.Name,
            Vertical(Field("Title", title), Field("Type", kind), Field("Description", description),
                Field("Web link or full local path (optional)", link), Field("Completion percentage", completion)),
            "Save resource", () =>
            {
                if (Clean(title).Length == 0) return "Enter a resource title.";
                if (!ReadInt(completion, 0, 100, out var percent)) return "Enter a completion percentage from 0 to 100.";
                if (Clean(link).Length > 0 && !AllowedLink(Clean(link))) return "Enter a full local path or an HTTP or HTTPS link.";
                var resource = new Resource(existing?.Id ?? Guid.NewGuid(), pillar.Id, Clean(title),
                    (ResourceKind)kind.SelectedItem, Clean(description), Clean(link), percent);
                var resources = Data.Resources.ToList();
                SetItem(resources, r => r.Id == resource.Id, resource);
                if (!Save(Data with { Resources = resources })) return "The resource could not be saved.";
                ShowPage("Roadmap", true);
                Notify("Resource saved.");
                return null;
            }, title);
    }

    private static bool AllowedLink(string link) => Path.IsPathFullyQualified(link) ||
        Uri.TryCreate(link, UriKind.Absolute, out var uri) && (uri.Scheme == "http" || uri.Scheme == "https");
}

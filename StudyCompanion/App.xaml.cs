using System.IO;
using System.Threading;
using System.Windows;

namespace StudyCompanion;

public partial class App : Application
{
    private Mutex? instance;
    private bool ownsInstance;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        try
        {
            var directory = Environment.GetEnvironmentVariable("STUDY_COMPANION_DATA");
            if (string.IsNullOrWhiteSpace(directory))
                directory = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Study Companion");
            directory = Path.GetFullPath(directory);
            var key = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(
                System.Text.Encoding.UTF8.GetBytes(directory.ToUpperInvariant())));
            instance = new Mutex(false, @"Local\StudyCompanion-" + key);
            try { ownsInstance = instance.WaitOne(0); }
            catch (AbandonedMutexException) { ownsInstance = true; }
            if (!ownsInstance)
            {
                MessageBox.Show("Study Companion is already open.", "Study Companion");
                Shutdown();
                return;
            }

            MainWindow = new MainWindow(new StudyStore(directory));
            MainWindow.Show();
        }
        catch (Exception ex)
        {
            MessageBox.Show($"Study Companion could not open its data.\n\n{ex.Message}", "Study Companion",
                MessageBoxButton.OK, MessageBoxImage.Error);
            Shutdown(1);
        }
    }

    protected override void OnExit(ExitEventArgs e)
    {
        if (ownsInstance) instance?.ReleaseMutex();
        instance?.Dispose();
        base.OnExit(e);
    }
}

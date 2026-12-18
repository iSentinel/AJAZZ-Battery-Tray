using System.Threading;
using System.Windows.Forms;

namespace AjazzBatteryTray;

internal static class Program
{
    [STAThread]
    private static void Main(string[] args)
    {
        if (args.Length > 0 && args[0] == UpdateInstaller.AfterUpdateSwitch)
        {
            // A portable copy was just replaced: wait for the old one, then start normally.
            UpdateInstaller.WaitForOldProcess(args);
            args = Array.Empty<string>();
        }
        if (args.Length > 0)
        {
            Environment.ExitCode = WindowsHidDiagnostics.Run(args);
            return;
        }
        using Mutex singleInstance = new(true, "Local\\AJAZZBatteryTray_AJ179_APEX", out bool first);
        if (!first)
        {
            MessageBox.Show("AJAZZ Battery Tray is already running.",
                "AJAZZ Battery Tray", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }

        ApplicationConfiguration.Initialize();
        FileLog.Write("INFO", "Application started");
        var context = new TrayAppContext();
        // The tray started, so the backup of an earlier version is no longer needed.
        UpdateInstaller.RemoveLeftover(Environment.ProcessPath ?? "");
        Application.Run(context);
    }
}

#if UPDATE_SELF_TEST
using System.Security.Cryptography;
#endif
using System.Diagnostics;
using System.Windows.Forms;

namespace AjazzBatteryTray;

internal static class Program
{
#if UPDATE_SELF_TEST
    // Everything between "#if UPDATE_SELF_TEST" and "#endif" exists only in
    // the test builds made by CI (dotnet publish -p:UpdateSelfTest=true).
    // Release builds do not contain these test commands.

    /// <summary>
    /// Test-only command for CI: apply a local file as a portable update of
    /// this EXE, exactly as the tray does after a verified download.
    /// </summary>
    private const string PortableUpdateTest = "--self-test-portable-update";

    /// <summary>Set to 1 in CI to make a freshly updated copy fail before its start is confirmed.</summary>
    private const string FailAfterUpdateTest = "AJAZZ_TEST_FAIL_AFTER_UPDATE";
#endif

    /// <summary>Name of the mutex that lets only one tray run per user.</summary>
    private const string SingleInstanceName = "Local\\AJAZZBatteryTray_AJ179_APEX";

    [STAThread]
    private static void Main(string[] args)
    {
        string exePath = Environment.ProcessPath ?? "";
        if (RunUpdateHelper(args))
            return;
        bool afterUpdate = args.Length > 0 && args[0] == UpdateInstaller.AfterUpdateSwitch;
        if (afterUpdate)
        {
            // A portable copy was just replaced: wait for the old one, then start normally.
            UpdateInstaller.WaitForOldProcess(args);
            args = Array.Empty<string>();
        }
#if UPDATE_SELF_TEST
        if (args.Length == 2 && args[0] == PortableUpdateTest)
        {
            Environment.ExitCode = RunPortableUpdateTest(args[1], exePath);
            return;
        }
#endif
        if (args.Length > 0)
        {
            Environment.ExitCode = WindowsHidDiagnostics.Run(args);
            return;
        }
        // A failed start right after an update is undone by the update helper,
        // which is still watching.
        RunSingleInstance(afterUpdate, exePath);
    }

    /// <summary>
    /// Normal start, with the helper lock held: repair what an interrupted
    /// update left. Returns false when the last update never confirmed its
    /// start; the caller then starts the rollback helper.
    /// </summary>
    /// <remarks>
    /// No helper can be working here: a helper takes the helper lock before
    /// the tray that started it quits, and this start holds that lock.
    /// </remarks>
    private static bool RepairInterruptedUpdate(string exePath)
    {
        if (UpdateInstaller.StartWasNotConfirmed(exePath))
        {
            FileLog.Write("WARN", "Updated version ended before confirming its start");
            return false;
        }
        UpdateInstaller.CleanUpInterruptedUpdate(exePath);
        return true;
    }

    /// <summary>
    /// Run as the update helper (a copy of this EXE in the temporary folder,
    /// see <see cref="PortableUpdate"/>) when started with a helper command.
    /// Returns false for any other command line.
    /// </summary>
    private static bool RunUpdateHelper(string[] args)
    {
        if (args.Length < 3 || !File.Exists(args[1]) || !int.TryParse(args[2], out int processId))
            return false;
        PortableUpdate.SuppressErrorDialogs();
        // The ready file goes next to this helper copy; the tray waits for it.
        var waits = new PortableUpdate.HelperWaits(PortableUpdate.WaitForExit,
            () => PortableUpdate.SignalReady(Environment.ProcessPath ?? ""));
        if (args[0] == PortableUpdate.FinishUpdateSwitch && args.Length == 4 &&
            args[3].Length == 64 && args[3].All(Uri.IsHexDigit))
            Environment.ExitCode = PortableUpdate.FinishUpdate(args[1], processId,
                Convert.FromHexString(args[3]), Process.Start, waits);
        else if (args[0] == PortableUpdate.FinishRollbackSwitch && args.Length == 3)
            PortableUpdate.FinishRollback(args[1], processId, Process.Start, waits);
        else
            return false;
        return true;
    }

    /// <summary>
    /// Run the tray once per user. Returns false when a fresh update failed
    /// to start, now or before it was confirmed last time (then the
    /// rollback helper has been started).
    /// The locks are taken in a fixed order (see
    /// <see cref="PortableUpdate.StartupLocks"/>), so a normal start and an
    /// update helper never wait for each other.
    /// </summary>
    private static bool RunSingleInstance(bool afterUpdate, string exePath)
    {
        using var locks = PortableUpdate.StartupLocks.Enter(SingleInstanceName, afterUpdate);
        if (!locks.IsFirstInstance)
        {
            locks.ReleaseHelperLock();
            MessageBox.Show("AJAZZ Battery Tray is already running.",
                "AJAZZ Battery Tray", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return true;
        }
        // Update files may be changed only by the copy that a helper started,
        // or while no helper works. If a helper is stuck, leave its files alone.
        bool mayTouchUpdateFiles = afterUpdate || locks.HelperLockHeld;
        if (!mayTouchUpdateFiles)
            FileLog.Write("WARN", "An update helper is still busy; update files are left as they are");
        else if (!afterUpdate && !RepairInterruptedUpdate(exePath))
        {
            locks.ReleaseHelperLock(); // the rollback helper needs it
            StartRollbackHelper(exePath);
            return false;
        }
        locks.ReleaseHelperLock();
        return RunTray(afterUpdate, exePath, mayTouchUpdateFiles);
    }

    /// <summary>
    /// Start the rollback helper while this copy still holds the
    /// single-instance mutex, so no other normal start runs before the
    /// helper holds the helper lock. The helper then waits until this copy
    /// has closed.
    /// </summary>
    private static void StartRollbackHelper(string exePath)
    {
        try
        {
            PortableUpdate.StartHelper(exePath, PortableUpdate.FinishRollbackSwitch, Process.Start);
        }
        catch (Exception error)
        {
            FileLog.Write("ERROR", "Rollback helper did not start; the next start tries again", error);
        }
    }

    /// <summary>
    /// Create the tray and run it until the user quits. Returns false when
    /// the freshly updated copy fails to start.
    /// </summary>
    private static bool RunTray(bool afterUpdate, string exePath, bool mayTouchUpdateFiles)
    {
        ApplicationConfiguration.Initialize();
        FileLog.Write("INFO", "Application started");
        TrayAppContext context;
        try
        {
#if UPDATE_SELF_TEST
            if (afterUpdate && Environment.GetEnvironmentVariable(FailAfterUpdateTest) == "1")
                throw new InvalidOperationException("Simulated start failure (CI test).");
#endif
            context = new TrayAppContext();
        }
        catch (Exception error) when (afterUpdate)
        {
            FileLog.Write("ERROR", "Updated version failed to start", error);
            return false;
        }
        if (mayTouchUpdateFiles)
            ConfirmStart(afterUpdate, exePath);
        Application.Run(context);
        return true;
    }

    /// <summary>
    /// Delete the backup of the previous version only after this copy has
    /// run without problems for a short time. This also applies to a normal
    /// start: an earlier start right after an update may have crashed, and
    /// the backup is then the only working version.
    /// </summary>
    private static void ConfirmStart(bool afterUpdate, string exePath)
    {
        var timer = new System.Windows.Forms.Timer { Interval = UpdateInstaller.ConfirmAfterMilliseconds };
        timer.Tick += (_, _) =>
        {
            timer.Dispose();
            UpdateInstaller.RemoveLeftover(exePath);
            if (afterUpdate)
                FileLog.Write("INFO", "Update confirmed: new version is running");
        };
        timer.Start();
    }

#if UPDATE_SELF_TEST
    /// <summary>Hash the given file locally and install it as a portable update (CI only).</summary>
    private static int RunPortableUpdateTest(string artifactPath, string exePath)
    {
        byte[] hash;
        using (var artifact = File.OpenRead(artifactPath)) hash = SHA256.HashData(artifact);
        var update = new UpdateInstaller.PreparedUpdate("v0.0.0", artifactPath, false, hash);
        try
        {
            return UpdateInstaller.Apply(update, exePath) ? 0 : 1;
        }
        catch (Exception error)
        {
            // The CI script prints app.log when this test fails.
            FileLog.Write("ERROR", "Portable update test failed", error);
            return 2;
        }
    }
#endif
}

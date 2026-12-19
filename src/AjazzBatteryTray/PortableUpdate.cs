using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security.Cryptography;

namespace AjazzBatteryTray;

/// <summary>
/// Replaces the portable EXE from a separate helper process, so the EXE is
/// never changed while it runs and is never missing.
/// </summary>
/// <remarks>
/// A running EXE cannot be overwritten. So the tray writes the checked new
/// file next to itself (<c>.new</c>), starts a copy of itself from the
/// temporary folder as a helper and quits. The tray quits only after the
/// helper has taken the helper lock and said so (a <c>.ready</c> file next
/// to the helper copy), so a normal start can never slip in between and
/// clean up the files of the running update. The helper then waits until
/// the tray has closed and:
/// <list type="number">
/// <item>copies the old EXE to <c>.old</c> (complete and on the disk first),</item>
/// <item>writes the <c>.pending</c> marker: an update is in progress,</item>
/// <item>checks the new file against the SHA-256 the tray handed over, with
/// the file locked, and moves exactly that checked file in place of the EXE
/// in one step,</item>
/// <item>starts the new version and watches it until it confirms its start
/// by deleting the marker. If it ends before that, the helper puts the old
/// version back in one step and starts it.</item>
/// </list>
/// If the helper itself is stopped (for example by a power loss), the next
/// normal start finds the marker and repairs the state; see
/// <see cref="UpdateInstaller.StartWasNotConfirmed"/>. While a helper
/// works it holds a lock; a normal start waits for it, so the two never
/// change the files at the same time.
/// </remarks>
public static class PortableUpdate
{
    /// <summary>Helper command: finish an update of the EXE given after it.</summary>
    public const string FinishUpdateSwitch = "--finish-update";

    /// <summary>Helper command: put the backup of the EXE given after it back.</summary>
    public const string FinishRollbackSwitch = "--finish-rollback";

    /// <summary>File name start of helper copies in the temporary folder.</summary>
    private const string HelperPrefix = "AJAZZBatteryTray-update-helper-";

    /// <summary>How long the helper watches the new version: its confirmation time plus a margin.</summary>
    private const int WatchMilliseconds = UpdateInstaller.ConfirmAfterMilliseconds + 20_000;

    /// <summary>Lock held by a working helper; one per Windows user session.</summary>
    private const string HelperLockName = "Local\\AJAZZBatteryTray_UpdateHelper";

    /// <summary>A normal start waits at most this long for a working helper.</summary>
    private const int HelperLockWaitMilliseconds = WatchMilliseconds + 60_000;

    /// <summary>Added to the helper copy's path: the file that says "I hold the lock".</summary>
    public const string ReadySuffix = ".ready";

    /// <summary>The tray waits at most this long for the helper to be ready.</summary>
    private const int ReadyWaitMilliseconds = 15_000;

    /// <summary>
    /// Called by the running tray: write the checked new file next to the
    /// EXE, check it again from the disk and start the helper. The tray must
    /// quit afterwards. An existing backup is never deleted: it may be the
    /// last version known to work, so the update is refused instead.
    /// </summary>
    public static void Begin(Stream verified, byte[] sha256, string exePath,
        Func<ProcessStartInfo, Process?> start)
    {
        if (File.Exists(exePath + UpdateInstaller.LeftoverSuffix))
            throw new InvalidOperationException("A backup from an earlier update still exists.");
        string staged = exePath + UpdateInstaller.StagedSuffix;
        DurableFile.Write(staged, verified);
        if (!CryptographicOperations.FixedTimeEquals(DurableFile.Hash(staged), sha256))
        {
            File.Delete(staged);
            throw new InvalidDataException("Update file was not written correctly.");
        }
        // The helper checks the file again against this sum right before using it.
        StartHelper(exePath, FinishUpdateSwitch, start, Convert.ToHexString(sha256));
    }

    /// <summary>
    /// Copy this EXE to the temporary folder and start the copy with the
    /// given helper command (and, for an update, the expected SHA-256 of the
    /// new file). The copy keeps working even while the EXE is being replaced.
    /// Returns only once the helper holds the helper lock; the caller must
    /// quit right after that. Throws, with the helper stopped, when the
    /// helper does not start or does not get ready in time.
    /// </summary>
    public static void StartHelper(string exePath, string command,
        Func<ProcessStartInfo, Process?> start, string? sha256Hex = null,
        int readyTimeoutMilliseconds = ReadyWaitMilliseconds)
    {
        string helper = Path.Combine(Path.GetTempPath(),
            HelperPrefix + Guid.NewGuid().ToString("N") + ".exe");
        File.Copy(exePath, helper);
        var info = new ProcessStartInfo(helper) { UseShellExecute = false };
        info.ArgumentList.Add(command);
        info.ArgumentList.Add(exePath);
        info.ArgumentList.Add(Environment.ProcessId.ToString());
        if (sha256Hex is not null) info.ArgumentList.Add(sha256Hex);
        Process? process = start(info);
        if (process is null)
        {
            File.Delete(helper);
            throw new InvalidOperationException("Update helper did not start.");
        }
        if (!WaitUntilReady(helper, process, readyTimeoutMilliseconds))
        {
            // Stop it, so it can never change the files after this copy goes on running.
            try { process.Kill(); }
            catch (Exception) { /* It has already ended. */ }
            throw new InvalidOperationException("Update helper did not get ready.");
        }
    }

    /// <summary>
    /// Wait until the helper has written its ready file (true), has ended
    /// without it, or the time is over (false).
    /// </summary>
    private static bool WaitUntilReady(string helper, Process process, int timeoutMilliseconds)
    {
        var watch = Stopwatch.StartNew();
        while (watch.ElapsedMilliseconds < timeoutMilliseconds)
        {
            if (File.Exists(helper + ReadySuffix)) return true;
            if (process.HasExited) return File.Exists(helper + ReadySuffix);
            Thread.Sleep(50);
        }
        return File.Exists(helper + ReadySuffix);
    }

    /// <summary>Helper: tell the tray that this helper (at <paramref name="helperPath"/>) holds the lock.</summary>
    public static void SignalReady(string helperPath) => File.WriteAllText(helperPath + ReadySuffix, "");

    /// <summary>
    /// Helper: replace the EXE once the tray (<paramref name="trayProcessId"/>)
    /// has closed, start the new version and watch it. The staged file is
    /// used only if it still has the SHA-256 <paramref name="expected"/>.
    /// Nothing is changed when the helper lock cannot be taken or the tray
    /// does not close in time. Returns 0 when the new version confirmed its
    /// start (or still runs), otherwise 1.
    /// </summary>
    public static int FinishUpdate(string exePath, int trayProcessId, byte[] expected,
        Func<ProcessStartInfo, Process?> start, HelperWaits waits)
    {
        using var helperLock = ClaimAndWait(trayProcessId, waits, "Update helper");
        if (helperLock is null)
            return 1;
        FileLog.Write("INFO", "Update helper: replacing the program");
        if (!SwapInNewVersion(exePath, expected))
        {
            TryStart(start, new ProcessStartInfo(exePath) { UseShellExecute = false });
            return 1;
        }
        var info = new ProcessStartInfo(exePath) { UseShellExecute = false };
        info.ArgumentList.Add(UpdateInstaller.AfterUpdateSwitch);
        info.ArgumentList.Add(trayProcessId.ToString());
        // A file Windows cannot start (damaged, not a program) counts as a failed start.
        Process? newVersion = TryStart(start, info);
        FileLog.Write("INFO", "Update helper: new version started, waiting for its confirmation");
        if (WaitForConfirmation(exePath, () => newVersion is null || newVersion.HasExited))
            return 0;
        RestoreBackup(exePath, start);
        return 1;
    }

    /// <summary>
    /// Helper: put the backup back once the failed new version
    /// (<paramref name="failedProcessId"/>) has closed, and start it.
    /// Nothing is changed when the helper lock cannot be taken or that copy
    /// does not close in time; the next start tries again.
    /// </summary>
    public static void FinishRollback(string exePath, int failedProcessId,
        Func<ProcessStartInfo, Process?> start, HelperWaits waits)
    {
        using var helperLock = ClaimAndWait(failedProcessId, waits, "Rollback helper");
        if (helperLock is not null)
            RestoreBackup(exePath, start);
    }

    /// <summary>
    /// How a helper waits, given from outside so tests can replace each part.
    /// </summary>
    /// <param name="WaitForExit">Wait for the program with this process id to close; true when it did.</param>
    /// <param name="SignalReady">Tell the program that started the helper that the lock is held.</param>
    /// <param name="LockTimeoutMilliseconds">How long to wait for the helper lock.</param>
    public sealed record HelperWaits(Func<int, bool> WaitForExit, Action SignalReady,
        int LockTimeoutMilliseconds = HelperLockWaitMilliseconds);

    /// <summary>
    /// First steps of every helper: take the helper lock, say "ready" (the
    /// program that started the helper may quit now), then wait for it to
    /// close. Returns the held lock, or null (lock released, nothing to do)
    /// when the lock or the close does not come in time.
    /// </summary>
    private static HelperLock? ClaimAndWait(int processId, HelperWaits waits, string who)
    {
        var helperLock = HelperLock.Take(waits.LockTimeoutMilliseconds);
        if (helperLock is null)
        {
            FileLog.Write("WARN", who + ": another helper is still working; nothing was changed");
            return null;
        }
        waits.SignalReady();
        if (waits.WaitForExit(processId))
            return helperLock;
        FileLog.Write("WARN", who + ": the program did not close; nothing was changed");
        helperLock.Dispose();
        return null;
    }

    /// <summary>
    /// Steps 1 to 3 of the update. Returns false, with the old EXE unchanged
    /// and the preparation removed, when the new file cannot be put in place.
    /// </summary>
    private static bool SwapInNewVersion(string exePath, byte[] expected)
    {
        string backup = exePath + UpdateInstaller.LeftoverSuffix;
        string pending = exePath + UpdateInstaller.PendingSuffix;
        if (File.Exists(backup))
        {
            FileLog.Write("WARN", "Update stopped: a backup from an earlier update still exists");
            return false;
        }
        try
        {
            DurableFile.Copy(exePath, backup);
            DurableFile.Write(pending, Stream.Null);
            DurableFile.ReplaceIfUnchanged(exePath + UpdateInstaller.StagedSuffix, exePath, expected);
            return true;
        }
        catch (Exception error)
        {
            // The one-step replacement did not happen, so the EXE is still the old one.
            FileLog.Write("ERROR", "Update could not replace the program; old version kept", error);
            File.Delete(pending);
            File.Delete(backup);
            File.Delete(exePath + UpdateInstaller.StagedSuffix);
            return false;
        }
    }

    /// <summary>
    /// Wait until the new version deletes the marker (true), ends before
    /// that (false), or the watch time is over (true: the next start decides).
    /// </summary>
    private static bool WaitForConfirmation(string exePath, Func<bool> hasEnded)
    {
        var watch = Stopwatch.StartNew();
        while (watch.ElapsedMilliseconds < WatchMilliseconds)
        {
            if (!File.Exists(exePath + UpdateInstaller.PendingSuffix)) return true;
            if (hasEnded()) return !File.Exists(exePath + UpdateInstaller.PendingSuffix);
            Thread.Sleep(250);
        }
        return true;
    }

    /// <summary>
    /// Keep the failed EXE as <c>.failed</c>, put the backup in its place in
    /// one step and start it. Does nothing when there is no backup.
    /// </summary>
    public static void RestoreBackup(string exePath, Func<ProcessStartInfo, Process?> start)
    {
        string backup = exePath + UpdateInstaller.LeftoverSuffix;
        if (!File.Exists(backup)) return;
        DurableFile.Copy(exePath, exePath + UpdateInstaller.FailedSuffix);
        DurableFile.Replace(backup, exePath);
        File.Delete(exePath + UpdateInstaller.PendingSuffix);
        FileLog.Write("WARN", "New version failed to start; previous version restored");
        TryStart(start, new ProcessStartInfo(exePath) { UseShellExecute = false });
    }

    /// <summary>Start a program; a start that throws is logged and returns null.</summary>
    private static Process? TryStart(Func<ProcessStartInfo, Process?> start, ProcessStartInfo info)
    {
        try
        {
            return start(info);
        }
        catch (Exception error)
        {
            FileLog.Write("ERROR", "Could not start " + info.FileName, error);
            return null;
        }
    }

    [DllImport("kernel32.dll")]
    private static extern uint SetErrorMode(uint mode);

    /// <summary>
    /// The helper runs without a window, so Windows must never stop it (or a
    /// program it starts) with an error message box, for example for a
    /// damaged EXE. Programs it starts take over this setting.
    /// </summary>
    public static void SuppressErrorDialogs()
    {
        const uint failCriticalErrors = 0x1, noGpFaultErrorBox = 0x2, noOpenFileErrorBox = 0x8000;
        if (OperatingSystem.IsWindows())
            SetErrorMode(failCriticalErrors | noGpFaultErrorBox | noOpenFileErrorBox);
    }

    /// <summary>Wait up to 30 seconds for a process to close; true when it has closed.</summary>
    public static bool WaitForExit(int processId)
    {
        try
        {
            using var process = Process.GetProcessById(processId);
            return process.WaitForExit(30_000);
        }
        catch (ArgumentException)
        {
            return true; // The process has already closed.
        }
    }

    /// <summary>Delete helper copies (and ready files) left in the temporary folder by earlier updates.</summary>
    public static void DeleteOldHelpers()
    {
        // Helper copies and their ready files.
        foreach (string helper in Directory.EnumerateFiles(Path.GetTempPath(), HelperPrefix + "*"))
        {
            try { File.Delete(helper); }
            catch (Exception) { /* Still running or locked; try again next time. */ }
        }
    }

    /// <summary>
    /// The helper lock (a named mutex). If a helper was stopped while it held
    /// the lock, the next one gets it at once. <see cref="Take"/> returns
    /// null when the lock is not free in time: the caller must then change
    /// no update file.
    /// </summary>
    internal sealed class HelperLock : IDisposable
    {
        private readonly Mutex mutex;

        private HelperLock(Mutex mutex) => this.mutex = mutex;

        public static HelperLock? Take(int timeoutMilliseconds)
        {
            var mutex = new Mutex(false, HelperLockName);
            try
            {
                if (mutex.WaitOne(timeoutMilliseconds)) return new HelperLock(mutex);
            }
            catch (AbandonedMutexException)
            {
                return new HelperLock(mutex); // an earlier helper was stopped; the lock is ours
            }
            mutex.Dispose();
            return null;
        }

        public void Dispose()
        {
            mutex.ReleaseMutex();
            mutex.Dispose();
        }
    }

    /// <summary>
    /// The locks of a starting tray, always taken in the same order so that
    /// no two programs can wait for each other: first the helper lock (only
    /// for a normal start), then the single-instance mutex. The new version
    /// started by a helper takes only the single-instance mutex, so it never
    /// waits for the helper that is watching it.
    /// </summary>
    public sealed class StartupLocks : IDisposable
    {
        private HelperLock? helperLock;
        private readonly Mutex singleInstance;

        private StartupLocks(HelperLock? helperLock, Mutex singleInstance, bool first)
        {
            this.helperLock = helperLock;
            this.singleInstance = singleInstance;
            IsFirstInstance = first;
        }

        /// <summary>True when no other copy of the tray runs.</summary>
        public bool IsFirstInstance { get; }

        /// <summary>True while the helper lock is held: only then may update files be repaired.</summary>
        public bool HelperLockHeld => helperLock is not null;

        /// <summary>Take the locks of a starting tray in the fixed order.</summary>
        public static StartupLocks Enter(string singleInstanceName, bool afterUpdate,
            int helperWaitMilliseconds = HelperLockWaitMilliseconds)
        {
            HelperLock? helper = afterUpdate ? null : HelperLock.Take(helperWaitMilliseconds);
            var singleInstance = new Mutex(true, singleInstanceName, out bool first);
            return new StartupLocks(helper, singleInstance, first);
        }

        /// <summary>Let helpers work again; the single-instance mutex stays held.</summary>
        public void ReleaseHelperLock()
        {
            helperLock?.Dispose();
            helperLock = null;
        }

        public void Dispose()
        {
            ReleaseHelperLock();
            if (IsFirstInstance) singleInstance.ReleaseMutex();
            singleInstance.Dispose();
        }
    }
}

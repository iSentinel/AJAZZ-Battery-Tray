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
/// temporary folder as a helper and quits. The helper waits until the tray
/// has closed and then:
/// <list type="number">
/// <item>copies the old EXE to <c>.old</c> (complete and on the disk first),</item>
/// <item>writes the <c>.pending</c> marker: an update is in progress,</item>
/// <item>puts the new file in place of the EXE in one step (MoveFileEx),</item>
/// <item>starts the new version and watches it until it confirms its start
/// by deleting the marker. If it ends before that, the helper puts the old
/// version back in one step and starts it.</item>
/// </list>
/// If the helper itself is stopped (for example by a power loss), the next
/// normal start finds the marker and repairs the state; see
/// <see cref="UpdateInstaller.StartWasNotConfirmed"/>.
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
        StartHelper(exePath, FinishUpdateSwitch, start);
    }

    /// <summary>
    /// Copy this EXE to the temporary folder and start the copy with the
    /// given helper command. The copy keeps working even while the EXE is
    /// being replaced.
    /// </summary>
    public static void StartHelper(string exePath, string command,
        Func<ProcessStartInfo, Process?> start)
    {
        string helper = Path.Combine(Path.GetTempPath(),
            HelperPrefix + Guid.NewGuid().ToString("N") + ".exe");
        File.Copy(exePath, helper);
        var info = new ProcessStartInfo(helper) { UseShellExecute = false };
        info.ArgumentList.Add(command);
        info.ArgumentList.Add(exePath);
        info.ArgumentList.Add(Environment.ProcessId.ToString());
        if (start(info) is null)
        {
            File.Delete(helper);
            throw new InvalidOperationException("Update helper did not start.");
        }
    }

    /// <summary>
    /// Helper: replace the EXE once the tray (<paramref name="trayProcessId"/>)
    /// has closed, start the new version and watch it. Returns 0 when the new
    /// version confirmed its start (or still runs), otherwise 1.
    /// </summary>
    public static int FinishUpdate(string exePath, int trayProcessId,
        Func<ProcessStartInfo, Process?> start, Action<int> waitForExit)
    {
        waitForExit(trayProcessId);
        if (!SwapInNewVersion(exePath))
        {
            start(new ProcessStartInfo(exePath) { UseShellExecute = false });
            return 1;
        }
        var info = new ProcessStartInfo(exePath) { UseShellExecute = false };
        info.ArgumentList.Add(UpdateInstaller.AfterUpdateSwitch);
        info.ArgumentList.Add(trayProcessId.ToString());
        Process? newVersion = start(info);
        if (WaitForConfirmation(exePath, () => newVersion is null || newVersion.HasExited))
            return 0;
        RestoreBackup(exePath, start);
        return 1;
    }

    /// <summary>
    /// Helper: put the backup back once the failed new version
    /// (<paramref name="failedProcessId"/>) has closed, and start it.
    /// </summary>
    public static void FinishRollback(string exePath, int failedProcessId,
        Func<ProcessStartInfo, Process?> start, Action<int> waitForExit)
    {
        waitForExit(failedProcessId);
        RestoreBackup(exePath, start);
    }

    /// <summary>
    /// Steps 1 to 3 of the update. Returns false, with the old EXE unchanged
    /// and the preparation removed, when the new file cannot be put in place.
    /// </summary>
    private static bool SwapInNewVersion(string exePath)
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
            DurableFile.Replace(exePath + UpdateInstaller.StagedSuffix, exePath);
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
        start(new ProcessStartInfo(exePath) { UseShellExecute = false });
    }

    /// <summary>Wait up to 30 seconds for a process to close.</summary>
    public static void WaitForExit(int processId)
    {
        try { Process.GetProcessById(processId).WaitForExit(30_000); }
        catch (ArgumentException) { /* The process has already closed. */ }
    }

    /// <summary>Delete helper copies left in the temporary folder by earlier updates.</summary>
    public static void DeleteOldHelpers()
    {
        foreach (string helper in Directory.EnumerateFiles(Path.GetTempPath(), HelperPrefix + "*.exe"))
        {
            try { File.Delete(helper); }
            catch (Exception) { /* Still running or locked; try again next time. */ }
        }
    }

    /// <summary>File steps that are complete on the disk before the next step starts.</summary>
    private static class DurableFile
    {
        private const uint ReplaceExisting = 0x1;
        private const uint WriteThrough = 0x8;

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern bool MoveFileEx(string existing, string target, uint flags);

        /// <summary>Write the stream to the file and make sure it is on the disk.</summary>
        public static void Write(string path, Stream content)
        {
            File.Delete(path); // a half-written file from an interrupted update
            using var target = new FileStream(path, FileMode.CreateNew, FileAccess.Write,
                FileShare.None, 81920, FileOptions.WriteThrough);
            content.CopyTo(target);
            target.Flush(true);
        }

        /// <summary>
        /// Copy a file so that the target is either missing or complete:
        /// write a temporary copy first, then put it in place in one step.
        /// </summary>
        public static void Copy(string source, string target)
        {
            string temporary = target + ".tmp";
            using (var input = File.OpenRead(source)) Write(temporary, input);
            Replace(temporary, target);
        }

        public static byte[] Hash(string path)
        {
            using var file = File.OpenRead(path);
            return SHA256.HashData(file);
        }

        /// <summary>
        /// Put <paramref name="source"/> in place of <paramref name="target"/>
        /// in one step: the target is either the old or the new file, never
        /// missing. Tries again for about ten seconds while another program
        /// (for example a virus scanner, or Windows just after the tray has
        /// closed) still holds one of the files.
        /// </summary>
        public static void Replace(string source, string target)
        {
            for (int attempt = 1; ; attempt++)
            {
                try
                {
                    MoveInOneStep(source, target);
                    return;
                }
                catch (IOException) when (attempt < 50)
                {
                    Thread.Sleep(200);
                }
            }
        }

        private static void MoveInOneStep(string source, string target)
        {
            if (!OperatingSystem.IsWindows())
            {
                File.Move(source, target, overwrite: true); // rename(2) is one step
                return;
            }
            if (!MoveFileEx(source, target, ReplaceExisting | WriteThrough))
                throw new IOException($"Could not replace {target}.",
                    Marshal.GetHRForLastWin32Error());
        }
    }
}

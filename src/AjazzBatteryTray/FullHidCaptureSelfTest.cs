using System.Diagnostics;

namespace AjazzBatteryTray;

/// <summary>
/// Checks the capture worker of <see cref="FullHidCapture"/> with real
/// processes. No device is needed and nothing is sent to one.
/// </summary>
internal static class FullHidCaptureSelfTest
{
    internal const string Switch = "--self-test-full-hid-capture";
    private const int WaitMilliseconds = 10_000;

    /// <summary>Returns 0 when all checks pass, else the number of the failed check.</summary>
    internal static int Run()
    {
        Func<bool>[] checks =
        {
            AnswerArrivesUnchanged, WorkerNeedsStartFromTray, TimeLimitStopsWorker,
            ClosingStopsWorker, WorkerEndsWithParent, OnlyOneCopyUsesDevices,
            WorkerStopsWithoutStartSignal
        };
        for (int i = 0; i < checks.Length; i++)
        {
            try { if (!checks[i]()) return i + 1; }
            catch (Exception error)
            {
                FileLog.Write("ERROR", $"Capture self-test {i + 1} failed", error);
                return i + 1;
            }
        }
        return 0;
    }

    private static bool AnswerArrivesUnchanged() =>
        FullHidCapture.ReadAsync(CancellationToken.None, FullHidCapture.SampleWorker)
            .GetAwaiter().GetResult() == FullHidCapture.Sample;

    /// <summary>The real worker, started directly with a redirected output, reads nothing.</summary>
    private static bool WorkerNeedsStartFromTray()
    {
        using Process worker = FullHidCapture.StartWorker(FullHidCapture.CaptureWorker);
        worker.StandardInput.Close();
        string output = worker.StandardOutput.ReadToEnd();
        return worker.WaitForExit(WaitMilliseconds) && worker.ExitCode == 1 && output.Length == 0;
    }

    private static bool TimeLimitStopsWorker()
    {
        int id = 0;
        // Long enough for the worker to start, so that a running one is stopped.
        return Throws<TimeoutException>(() => FullHidCapture.ReadAsync(CancellationToken.None,
            FullHidCapture.HangingWorker, timeoutSeconds: 5, ready: x => id = x)) && HasEnded(id);
    }

    /// <summary>Closes only after the worker has reported that it is running.</summary>
    private static bool ClosingStopsWorker()
    {
        int id = 0;
        using var closing = new CancellationTokenSource();
        return Throws<OperationCanceledException>(() => FullHidCapture.ReadAsync(closing.Token,
            FullHidCapture.HangingWorker, ready: x => { id = x; closing.Cancel(); })) && HasEnded(id);
    }

    /// <summary>Windows closes the input when the tray is ended by force; do the same here.</summary>
    private static bool WorkerEndsWithParent()
    {
        using Process worker = StartHangingWorker();
        worker.StandardInput.Close();
        return worker.WaitForExit(WaitMilliseconds);
    }

    /// <summary>
    /// A tray started again while an old worker still runs must not use the
    /// devices, and may use them once that worker is gone.
    /// </summary>
    private static bool OnlyOneCopyUsesDevices()
    {
        using Process worker = StartHangingWorker();
        try
        {
            AjazzHidReader.Batch busy = new AjazzHidReader().ReadAll();
            if (busy.Summary.PresenceKnown || busy.Summary.Details != AjazzHidReader.BusyDetails ||
                !Throws<FullHidCapture.DeviceBusyException>(
                    () => FullHidCapture.ReadAsync(CancellationToken.None)))
                return false;
        }
        finally { FullHidCapture.StopWorker(worker); }
        if (!worker.WaitForExit(WaitMilliseconds)) return false;
        using AjazzIoLease? lease = AjazzIoLease.TryAcquire();
        return lease is not null;
    }

    /// <summary>
    /// The input stays open, but the start signal never comes. The worker must
    /// end by its own limit, so this check takes about 42 seconds.
    /// </summary>
    private static bool WorkerStopsWithoutStartSignal()
    {
        using Process worker = FullHidCapture.StartWorker(FullHidCapture.CaptureWorker);
        try
        {
            return worker.WaitForExit(FullHidCapture.WorkerLimitSeconds * 1000 + WaitMilliseconds) &&
                worker.ExitCode == FullHidCapture.ExitStopped;
        }
        finally { FullHidCapture.StopWorker(worker); }
    }

    /// <summary>Start a worker that never answers and wait until it holds the device lock.</summary>
    private static Process StartHangingWorker()
    {
        Process worker = FullHidCapture.StartWorker(FullHidCapture.HangingWorker);
        FullHidCapture.SendStart(worker);
        if (worker.StandardOutput.ReadLine() != FullHidCapture.ReadyLine)
            throw new InvalidOperationException("Test worker did not start");
        return worker;
    }

    private static bool Throws<TError>(Func<Task> action) where TError : Exception
    {
        try { action().GetAwaiter().GetResult(); }
        catch (TError) { return true; }
        return false;
    }

    /// <summary>True when the worker had started and its process is gone.</summary>
    private static bool HasEnded(int id)
    {
        if (id == 0) return false;
        try
        {
            using Process process = Process.GetProcessById(id);
            return process.HasExited;
        }
        catch (ArgumentException) { return true; }
    }
}

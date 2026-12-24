using System.ComponentModel;
using System.Diagnostics;
using System.Text;
using System.Text.Json;

namespace AjazzBatteryTray;

/// <summary>
/// Reads the full battery buffers in a second copy of this program.
/// Windows cannot cancel a device request that never ends, but it can end
/// the program that waits for it. The tray itself therefore never gets stuck.
/// </summary>
/// <remarks>
/// The raw bytes go to the tray through a pipe and are never written to disk.
/// </remarks>
internal static class FullHidCapture
{
    /// <summary>Longest time one capture may take.</summary>
    internal const int TimeoutSeconds = 40;

    internal const string SelfTestSwitch = "--self-test-full-hid-capture";
    private const string CaptureWorker = "--full-hid-worker";
    private const string SampleWorker = "--full-hid-sample-worker";
    private const string HangingWorker = "--full-hid-hanging-worker";

    /// <summary>Answer of the test worker; the letters check the text encoding.</summary>
    private static readonly Result Sample = new("sample", "unverified", "HID — тест, їжак");

    /// <summary>What one capture found, as text for the report.</summary>
    /// <param name="Inventory">List of the matching HID interfaces.</param>
    /// <param name="Summary">Number of receivers and the first valid charge.</param>
    /// <param name="Matrix">Every request and answer, with the raw bytes.</param>
    internal sealed record Result(string Inventory, string Summary, string Matrix);

    /// <summary>True when the command line asks for one of the workers.</summary>
    internal static bool IsWorker(string mode) =>
        mode is CaptureWorker or SampleWorker or HangingWorker;

    /// <summary>
    /// Start a worker and wait for its answer. The worker has always ended
    /// when this method returns, so the caller may safely poll again.
    /// </summary>
    /// <param name="closing">Cancelled when the tray closes; stops the worker.</param>
    /// <exception cref="TimeoutException">The worker took too long and was stopped.</exception>
    /// <exception cref="OperationCanceledException">The tray is closing.</exception>
    internal static async Task<Result> ReadAsync(CancellationToken closing,
        string mode = CaptureWorker, int timeoutSeconds = TimeoutSeconds)
    {
        closing.ThrowIfCancellationRequested();
        using Process worker = StartWorker(mode);
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(closing);
        using var stop = deadline.Token.Register(() => StopWorker(worker));
        deadline.CancelAfter(TimeSpan.FromSeconds(timeoutSeconds));

        // The pipe closes when the worker ends, also when it was stopped.
        string answer = await worker.StandardOutput.ReadToEndAsync();
        await worker.WaitForExitAsync();
        if (worker.ExitCode == 0)
            return JsonSerializer.Deserialize<Result>(answer) ?? throw new InvalidDataException();
        closing.ThrowIfCancellationRequested();
        if (deadline.IsCancellationRequested)
            throw new TimeoutException();
        throw new IOException("Capture worker failed");
    }

    private static Process StartWorker(string mode)
    {
        ProcessStartInfo start = new(Environment.ProcessPath!)
        {
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = true,
            StandardOutputEncoding = Encoding.UTF8
        };
        start.ArgumentList.Add(mode);
        return Process.Start(start) ?? throw new IOException("Capture worker did not start");
    }

    private static void StopWorker(Process worker)
    {
        try { worker.Kill(); }
        catch (InvalidOperationException) { /* It has already ended. */ }
        catch (Win32Exception) { /* It is ending now, or its own time limit ends it. */ }
    }

    /// <summary>Run as the worker: collect the data and write it to the pipe.</summary>
    internal static int RunWorker(string mode)
    {
        // Started by hand there is no pipe, and nobody asked for consent.
        if (!Console.IsOutputRedirected) return 1;
        // Ends the worker even if the tray was closed by force meanwhile.
        using var ownLimit = new System.Threading.Timer(_ => Environment.Exit(124), null,
            TimeSpan.FromSeconds(TimeoutSeconds + 2), Timeout.InfiniteTimeSpan);
        try
        {
            if (mode == HangingWorker) Thread.Sleep(Timeout.Infinite);
            Result result = mode == SampleWorker ? Sample : Capture();
            using Stream output = Console.OpenStandardOutput();
            JsonSerializer.Serialize(output, result);
            return 0;
        }
        catch (Exception error)
        {
            FileLog.Write("WARN", "Full HID capture failed: " + error.GetType().Name);
            return 1;
        }
    }

    private static Result Capture()
    {
        string inventory = ExtendedDeviceDiagnostics.ReadInventory();
        AjazzHidReader.Batch batch = new AjazzHidReader().ReadAll(captureProtocol: true);
        string summary = $"Fresh enumeration known={batch.Summary.PresenceKnown}; " +
            $"receiver count={batch.Receivers.Count}; " +
            $"first valid battery={batch.Summary.Percent?.ToString() ?? "unavailable"}";
        string matrix = batch.Summary.Attempts is { } trace
            ? string.Join("\n", trace) : "No trace";
        return new Result(inventory, summary, matrix);
    }

    /// <summary>
    /// Check without any device that an answer arrives unchanged, and that a
    /// worker that never answers is stopped by the time limit and on closing.
    /// Returns 0 when all three checks pass.
    /// </summary>
    internal static int SelfTest()
    {
        try
        {
            if (ReadAsync(CancellationToken.None, SampleWorker).GetAwaiter().GetResult() != Sample)
                return 1;
            if (!EndsWith<TimeoutException>(CancellationToken.None, timeoutSeconds: 1))
                return 1;
            // Created only now, so that the worker is running when it fires.
            using var closing = new CancellationTokenSource(TimeSpan.FromSeconds(1));
            return EndsWith<OperationCanceledException>(closing.Token, TimeoutSeconds) ? 0 : 1;
        }
        catch (Exception) { return 1; }
    }

    /// <summary>True when waiting for the hanging worker ends with the given error.</summary>
    private static bool EndsWith<TError>(CancellationToken closing, int timeoutSeconds)
        where TError : Exception
    {
        try { ReadAsync(closing, HangingWorker, timeoutSeconds).GetAwaiter().GetResult(); }
        catch (TError) { return true; }
        return false;
    }
}

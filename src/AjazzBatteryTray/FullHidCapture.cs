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
/// The tray starts the worker with one byte on its input and keeps that input
/// open. Without the byte the worker does nothing. When the input closes, the
/// tray is gone and the worker ends too. The start byte only prevents a start
/// by mistake: another program of the same user can send it as well.
/// <see cref="AjazzIoLease"/> then still keeps readings from overlapping.
/// The worker answers with
/// <see cref="ReadyLine"/> and then the result. The raw bytes use only this
/// pipe and are never written to disk.
/// </remarks>
internal static class FullHidCapture
{
    /// <summary>Longest time one capture may take.</summary>
    internal const int TimeoutSeconds = 40;

    internal const string CaptureWorker = "--full-hid-worker";
    internal const string SampleWorker = "--full-hid-sample-worker";
    internal const string HangingWorker = "--full-hid-hanging-worker";

    /// <summary>Limit of the worker itself, in case the tray does not stop it.</summary>
    internal const int WorkerLimitSeconds = TimeoutSeconds + 2;

    /// <summary>First line of the worker: it holds the device lock and begins.</summary>
    internal const string ReadyLine = "ready";

    private const byte StartByte = 0x41;
    private const int ExitFailed = 1;
    private const int ExitBusy = 3;
    internal const int ExitStopped = 124;

    /// <summary>Answer of the test worker; the letters check the text encoding.</summary>
    internal static readonly Result Sample = new("sample", "unverified", "HID — тест, їжак");

    /// <summary>What one capture found, as text for the report.</summary>
    /// <param name="Inventory">List of the matching HID interfaces.</param>
    /// <param name="Summary">Number of receivers and the first valid charge.</param>
    /// <param name="Matrix">Every request and answer, with the raw bytes.</param>
    internal sealed record Result(string Inventory, string Summary, string Matrix);

    /// <summary>Another copy of the program is using the devices now.</summary>
    internal sealed class DeviceBusyException : IOException { }

    /// <summary>True when the command line asks for one of the workers.</summary>
    internal static bool IsWorker(string mode) =>
        mode is CaptureWorker or SampleWorker or HangingWorker;

    /// <summary>
    /// Start a worker and wait for its answer. The worker has always ended
    /// when this method returns, so the caller may safely poll again.
    /// </summary>
    /// <param name="closing">Cancelled when the tray closes; stops the worker.</param>
    /// <param name="ready">Called with the process number once the worker has begun.</param>
    /// <exception cref="TimeoutException">The worker took too long and was stopped.</exception>
    /// <exception cref="DeviceBusyException">Another copy is using the devices.</exception>
    /// <exception cref="OperationCanceledException">The tray is closing.</exception>
    internal static async Task<Result> ReadAsync(CancellationToken closing,
        string mode = CaptureWorker, int timeoutSeconds = TimeoutSeconds, Action<int>? ready = null)
    {
        closing.ThrowIfCancellationRequested();
        using Process worker = StartWorker(mode);
        try
        {
            using var deadline = CancellationTokenSource.CreateLinkedTokenSource(closing);
            using var stop = deadline.Token.Register(() => StopWorker(worker));
            deadline.CancelAfter(TimeSpan.FromSeconds(timeoutSeconds));

            SendStart(worker);
            if (await worker.StandardOutput.ReadLineAsync() == ReadyLine) ready?.Invoke(worker.Id);
            // The pipe closes when the worker ends, also when it was stopped.
            string answer = await worker.StandardOutput.ReadToEndAsync();
            await worker.WaitForExitAsync();
            if (worker.ExitCode == 0)
                return JsonSerializer.Deserialize<Result>(answer) ?? throw new InvalidDataException();
            closing.ThrowIfCancellationRequested();
            if (deadline.IsCancellationRequested) throw new TimeoutException();
            throw worker.ExitCode == ExitBusy
                ? new DeviceBusyException() : new IOException("Capture worker failed");
        }
        finally
        {
            StopWorker(worker);
            await worker.WaitForExitAsync();
        }
    }

    internal static Process StartWorker(string mode)
    {
        ProcessStartInfo start = new(Environment.ProcessPath!)
        {
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            StandardOutputEncoding = Encoding.UTF8
        };
        start.ArgumentList.Add(mode);
        return Process.Start(start) ?? throw new IOException("Capture worker did not start");
    }

    /// <summary>Allow the worker to begin. Its input stays open on purpose.</summary>
    internal static void SendStart(Process worker)
    {
        worker.StandardInput.BaseStream.WriteByte(StartByte);
        worker.StandardInput.BaseStream.Flush();
    }

    internal static void StopWorker(Process worker)
    {
        try { worker.Kill(); }
        catch (InvalidOperationException) { /* It has already ended. */ }
        catch (Win32Exception) { /* It is ending now, or its own time limit ends it. */ }
    }

    /// <summary>Run as the worker: collect the data and write it to the pipe.</summary>
    internal static int RunWorker(string mode)
    {
        // A second limit, in case the tray itself no longer reacts. It also
        // covers a start signal that never comes.
        using var ownLimit = new System.Threading.Timer(_ => Environment.Exit(ExitStopped), null,
            TimeSpan.FromSeconds(WorkerLimitSeconds), Timeout.InfiniteTimeSpan);
        using Stream input = Console.OpenStandardInput();
        if (input.ReadByte() != StartByte) return ExitFailed;
        EndWithParent(input);
        try
        {
            using AjazzIoLease? lease = AjazzIoLease.TryAcquire();
            if (lease is null) return ExitBusy;
            using Stream output = Console.OpenStandardOutput();
            output.Write(Encoding.UTF8.GetBytes(ReadyLine + "\n"));
            output.Flush();
            if (mode == HangingWorker) Thread.Sleep(Timeout.Infinite);
            JsonSerializer.Serialize(output, mode == SampleWorker ? Sample : Capture());
            return 0;
        }
        catch (Exception error)
        {
            FileLog.Write("WARN", "Full HID capture failed: " + error.GetType().Name);
            return ExitFailed;
        }
    }

    /// <summary>End this worker as soon as the program that started it is gone.</summary>
    private static void EndWithParent(Stream input)
    {
        var watch = new Thread(() =>
        {
            // Nothing more is sent, so this returns only when the input closes.
            input.ReadByte();
            Environment.Exit(ExitStopped);
        }) { IsBackground = true };
        watch.Start();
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
}

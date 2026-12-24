using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace AjazzBatteryTray;

/// <summary>Queries the shared AJAZZ APEX 8K receiver vendor collection.</summary>
public sealed class AjazzHidReader
{
    /// <summary>PresenceKnown is false when Windows could not enumerate USB.</summary>
    public sealed record Reading(bool ReceiverPresent, int? Percent,
        string Details, bool PresenceKnown = true,
        IReadOnlyList<string>? Attempts = null);

    /// <summary>One receiver, identified locally; never export Key.</summary>
    /// <param name="Model">Mouse model the mouse reported, or null when not known yet.</param>
    public sealed record ReceiverReading(string Key, ushort? Revision, Reading Reading,
        bool Sampled = true, DateTimeOffset? MeasuredAt = null, long CompletedTick = 0,
        string? Model = null);

    // Mouse identity question through the dock (same steps as the web
    // driver and the Linux tool): how often and how many times to check
    // that the mouse has answered, then how many times to read the answer.
    private const int ModelReadyDelayMs = 30;
    private const int ModelReadyAttempts = 30;
    private const int ModelReadDelayMs = 80;
    private const int ModelReadAttempts = 5;

    // Model per receiver, asked once while the same dock stays plugged in.
    private readonly MouseModelCache _models = new();

    /// <summary>Reading details when another copy of the program uses the devices.</summary>
    internal const string BusyDetails = "Devices are in use by another copy";

    public sealed record Batch(Reading Summary, IReadOnlyList<ReceiverReading> Receivers);

    public static ReceiverReading? Primary(IReadOnlyList<ReceiverReading> receivers)
        => receivers.FirstOrDefault(x => x.Reading.Percent.HasValue)
            ?? receivers.FirstOrDefault();

    public Batch ReadAll(bool captureProtocol = false, Func<string, bool>? shouldSample = null,
        Action<string>? progress = null, bool redactRaw = false)
    {
        List<string> attempts = new();
        List<ReceiverReading> receivers = new();
        try
        {
            using AjazzIoLease? lease = AjazzIoLease.TryAcquire();
            if (lease is null)
            {
                progress?.Invoke("STEP: " + BusyDetails + "; nothing was sent");
                return new Batch(new Reading(false, null, BusyDetails, PresenceKnown: false,
                    Attempts: new[] { BusyDetails }), Array.Empty<ReceiverReading>());
            }
            progress?.Invoke("STEP: enumerating receiver HID paths");
            IReadOnlyList<string> paths = HidNative.FindAjazzPaths();
            attempts.Add($"Matching MI_02 paths: {paths.Count}");
            progress?.Invoke($"STEP: found {paths.Count} matching MI_02 paths");
            foreach (string path in paths.Distinct(StringComparer.OrdinalIgnoreCase))
            {
                string key = ReceiverIdentity.LocalKey(path);
                if (!captureProtocol && shouldSample is not null && !shouldSample(key))
                {
                    attempts.Add($"Interface: {DiagnosticHidIdentity.FromPath(path)}; scheduled skip");
                    receivers.Add(new ReceiverReading(key, null,
                        new Reading(true, null, "Sampling not due"), Sampled: false));
                    continue;
                }
                List<string> trace = new();
                if (captureProtocol) trace.Add($"[Receiver #{receivers.Count + 1}]");
                Reading? reading;
                ushort? revision = null;
                try
                {
                    reading = QueryPath(path, trace, out revision, captureProtocol,
                        progress, redactRaw);
                }
                catch (Exception error)
                {
                    trace.Add("  Receiver poll exception: " + error.GetType().Name);
                    reading = null;
                }
                reading ??= new Reading(true, null, "HID collection unavailable");
                string? model = ModelFor(key, revision, path, reading,
                    captureProtocol);
                receivers.Add(new ReceiverReading(key,
                    revision, reading with { Attempts = trace.ToArray() },
                    MeasuredAt: DateTimeOffset.UtcNow, CompletedTick: Environment.TickCount64,
                    Model: model));
                if (captureProtocol)
                    trace.Add($"  Receiver result: {reading.Percent?.ToString() ?? "unavailable"}; {reading.Details}");
                attempts.AddRange(trace);
            }

            _models.ForgetMissing(receivers.Select(x => x.Key));
            Reading summary = Primary(receivers)?.Reading
                ?? new Reading(paths.Count > 0, null, paths.Count > 0
                    ? "Receiver found; mouse may be asleep" : "Receiver not found");
            return new Batch(summary with { Attempts = attempts.ToArray() }, receivers);
        }
        catch (Exception error)
        {
            FileLog.Write("WARN", "HID read failed: " + error.GetType().Name);
            attempts.Add("Poll exception: " + error.GetType().Name);
            return new Batch(new Reading(false, null, "HID read error; see log",
                PresenceKnown: false, Attempts: attempts.ToArray()), Array.Empty<ReceiverReading>());
        }
    }

    /// <summary>Sends only the documented dock RTC command to the matching HID collection.</summary>
    public bool TrySyncDockClock(DateTime localTime)
    {
        try
        {
            using AjazzIoLease? lease = AjazzIoLease.TryAcquire();
            if (lease is null) return false;
            foreach (string path in HidNative.FindAjazzPaths())
            {
                using SafeFileHandle handle = HidNative.Open(path);
                if (handle.IsInvalid || !HidNative.TryGetCaps(handle, out var caps))
                {
                    continue;
                }

                if (caps.UsagePage != 0xFFFF || caps.Usage != 0x02 ||
                    caps.FeatureReportByteLength is < 65 or > 256)
                {
                    continue;
                }

                byte[] frame = DockClockReport.Create(
                    localTime, caps.FeatureReportByteLength);
                if (HidNative.SendApprovedFeature(handle, frame))
                {
                    return true;
                }
            }
        }
        catch (Exception error)
        {
            FileLog.Write("WARN", "Dock clock HID transfer failed", error);
        }

        return false;
    }

    /// <summary>
    /// Ask an awake mouse once for its model and remember the answer
    /// for this receiver. Returns null while the model is not known.
    /// </summary>
    private string? ModelFor(string key, ushort? revision, string path,
        Reading reading, bool captureProtocol)
    {
        if (_models.Lookup(key, revision) is string known) return known;
        // Ask only in normal polling and only right after the mouse sent
        // its charge: a sleeping mouse cannot answer, and diagnostic
        // captures must keep showing the battery messages alone.
        if (captureProtocol || !reading.Percent.HasValue) return null;
        string? model = QueryModel(path);
        if (model is null) return null;
        _models.Remember(key, revision, model);
        FileLog.Write("INFO", "Mouse model reported: " + model);
        return model;
    }

    /// <summary>
    /// Send the read-only identity question through the dock: ask, wait
    /// until the dock says the mouse answered, fetch the answer, decode it.
    /// </summary>
    private static string? QueryModel(string path)
    {
        try
        {
            using SafeFileHandle handle = HidNative.Open(path);
            if (handle.IsInvalid || !HidNative.TryGetCaps(handle, out var caps))
                return null;
            var ids = HidNative.GetAttributes(handle);
            int length = caps.FeatureReportByteLength;
            // The path may now lead to another device (unplugged or
            // replaced since the battery poll): check it again first.
            if (!MouseModel.IsDockEndpoint(caps.UsagePage, caps.Usage, length,
                    ids?.VendorID, ids?.ProductID))
            {
                FileLog.Write("WARN", "Mouse model query skipped: not the dock interface");
                return null;
            }
            if (!HidNative.SendApprovedFeature(handle, MouseModel.IdentityRequest(length)) ||
                !WaitDockReady(handle, length) ||
                !HidNative.SendApprovedFeature(handle, MouseModel.FetchRequest(length)))
                return null;
            for (int attempt = 0; attempt < ModelReadAttempts; attempt++)
            {
                Thread.Sleep(ModelReadDelayMs);
                if (ReadEither(handle, length, reply => MouseModel.Parse(reply)) is string model)
                    return model;
            }
        }
        catch (Exception error)
        {
            FileLog.Write("WARN", "Mouse model query failed", error);
        }
        return null;
    }

    /// <summary>Repeat the battery status request until the dock's "ready" flag is set.</summary>
    private static bool WaitDockReady(SafeFileHandle handle, int length)
    {
        byte[] poll = new byte[length];
        poll[1] = 0xF7;
        for (int attempt = 0; attempt < ModelReadyAttempts; attempt++)
        {
            if (!HidNative.SendApprovedFeature(handle, poll)) return false;
            Thread.Sleep(ModelReadyDelayMs);
            if (ReadEither(handle, length,
                    status => MouseModel.IsDockReady(status) ? "ready" : null) is not null)
                return true;
        }
        return false;
    }

    /// <summary>
    /// Read a feature report as report 05 and then as report 00 (Windows
    /// has returned useful data for both) and decode it with <paramref name="decode"/>.
    /// </summary>
    private static string? ReadEither(SafeFileHandle handle, int length,
        Func<byte[], string?> decode)
    {
        foreach (byte reportId in new byte[] { 0x05, 0x00 })
        {
            byte[] buffer = new byte[length];
            buffer[0] = reportId;
            if (HidNative.HidD_GetFeature(handle, buffer, length) &&
                decode(buffer) is string value)
                return value;
        }
        return null;
    }

    private static Reading? QueryPath(string path, List<string> attempts, out ushort? revision,
        bool captureProtocol, Action<string>? progress, bool redactRaw)
    {
        revision = null;
        attempts.Add($"Interface: {DiagnosticHidIdentity.FromPath(path)}");
        progress?.Invoke("STEP: opening matched receiver interface");
        using SafeFileHandle handle = HidNative.Open(path);
        progress?.Invoke(handle.IsInvalid ? "STEP: HID open failed" :
            "STEP: HID open succeeded");
        if (handle.IsInvalid)
        {
            attempts.Add($"  Open failed: Win32 {Marshal.GetLastWin32Error()}");
            return null;
        }
        if (!HidNative.TryGetCaps(handle, out var caps))
        {
            attempts.Add("  HID capabilities unavailable");
            return null;
        }

        if (caps.UsagePage != 0xFFFF || caps.Usage != 0x02)
        {
            attempts.Add($"  Skipped collection: {caps.UsagePage:X4}:{caps.Usage:X4}");
            return null;
        }

        var attributes = HidNative.GetAttributes(handle);
        revision = attributes?.VersionNumber;
        if (attributes is { } identity &&
            (identity.VendorID != 0x3151 || identity.ProductID != 0x5007))
        {
            attempts.Add("  Descriptor VID/PID mismatch; skipped");
            return null;
        }
        attempts.Add($"  USB revision: {(revision.HasValue ? $"0x{revision:X4}" : "unknown")}");
        attempts.Add($"  Feature report size: {caps.FeatureReportByteLength}");
        if (captureProtocol)
            attempts.Add($"  Usage: {caps.UsagePage:X4}:{caps.Usage:X4}; input={caps.InputReportByteLength}; output={caps.OutputReportByteLength}");
        // Normal polling retains the original order and timing.
        int? firstValid = null;
        int validAttempts = 0, totalAttempts = 0;
        foreach (var (length, delay) in ApexProtocolMatrix.Build(caps.FeatureReportByteLength, captureProtocol))
        {
            int? percent = PollBattery(handle, length, attempts, delay,
                captureProtocol, progress, redactRaw);
            totalAttempts++;
            if (percent.HasValue)
            {
                if (!captureProtocol)
                    return new Reading(true, percent, "2.4 GHz / 8K");
                firstValid ??= percent;
                validAttempts++;
            }
        }
        if (captureProtocol)
            attempts.Add($"  Matrix result: {validAttempts}/{totalAttempts} valid replies; first valid={firstValid?.ToString() ?? "unavailable"}");
        return firstValid.HasValue ? new Reading(true, firstValid, "2.4 GHz / 8K") :
            new Reading(true, null, "No valid battery status report");
    }

    private static int? PollBattery(SafeFileHandle handle, int length,
        List<string> attempts, int delayMs, bool captureProtocol,
        Action<string>? progress, bool redactRaw)
    {
        // Only the existing allowlisted zero-payload telemetry request.
        byte[] poll = new byte[length];
        poll[1] = 0xF7;
        if (captureProtocol)
            attempts.Add($"  Attempt UTC={DateTimeOffset.UtcNow:O}; delay={delayMs}ms; " +
                (redactRaw ? $"TX[{length}]=approved F7 zero-payload request" :
                 $"TX[{length}]={Convert.ToHexString(poll)}"));
        progress?.Invoke($"STEP: SET F7 begin length={length}");
        Stopwatch elapsed = Stopwatch.StartNew();
        bool sent = HidNative.SendApprovedFeature(handle, poll);
        int sendError = sent ? 0 : Marshal.GetLastWin32Error();
        long setMs = elapsed.ElapsedMilliseconds;
        progress?.Invoke($"STEP: SET F7 {(sent ? "OK" : "FAILED")} Win32={sendError} elapsed={setMs}ms");
        if (!sent)
        {
            attempts.Add($"  SET F7 ({length} bytes): failed, Win32 {sendError}");
            if (captureProtocol) attempts.Add($"  SET elapsed={setMs}ms; GET skipped");
            return null;
        }

        elapsed.Restart();
        Thread.Sleep(delayMs);
        string timing = $"SET elapsed={setMs}ms; actual wait={elapsed.ElapsedMilliseconds}ms";
        int? percent = GetAndParse(handle, length, 0x05, timing, attempts,
            captureProtocol, progress, redactRaw);
        // The dock's command report has no report ID. Reading it as report
        // 00 returned the real AJ159 charge on Linux while report 05 gave a
        // zero field on Windows, so try 00 when 05 has no valid value.
        return percent ?? GetAndParse(handle, length, 0x00, timing, attempts,
            captureProtocol, progress, redactRaw);
    }

    /// <summary>Read one battery reply with the given report ID and decode it.</summary>
    private static int? GetAndParse(SafeFileHandle handle, int length, byte reportId,
        string timing, List<string> attempts, bool captureProtocol,
        Action<string>? progress, bool redactRaw)
    {
        string id = reportId.ToString("X2");
        byte[] response = new byte[length];
        response[0] = reportId;
        if (captureProtocol)
            attempts.Add(redactRaw ?
                $"  GET request buffer[{length}]: report {id}, rest zero" :
                $"  GET request buffer[{length}]={Convert.ToHexString(response)}");
        progress?.Invoke($"STEP: GET {id} begin length={length}");
        Stopwatch elapsed = Stopwatch.StartNew();
        bool received = HidNative.HidD_GetFeature(handle, response, length);
        int getError = received ? 0 : Marshal.GetLastWin32Error();
        long getMs = elapsed.ElapsedMilliseconds;
        progress?.Invoke($"STEP: GET {id} {(received ? "OK" : "FAILED")} Win32={getError} elapsed={getMs}ms");
        if (captureProtocol)
            attempts.Add($"  {timing}; GET elapsed={getMs}ms");
        if (!received)
        {
            attempts.Add($"  SET F7 OK; GET {id} ({length} bytes): failed, Win32 {getError}");
            return null;
        }

        int? percent = BatteryReportParser.ParseWindowsFeature(response);
        attempts.Add($"  SET F7 / GET {id} ({length} bytes): OK; " +
            $"header={DiagnosticHidIdentity.BatteryHeader(response)}; " +
            (percent.HasValue ? $"battery={percent}%" : "no valid battery"));
        if (captureProtocol)
        {
            attempts.Add(redactRaw ?
                $"  RX prefix[{length}]={DiagnosticHidIdentity.SafeFeaturePreview(response)}" :
                $"  RX buffer[{length}]={Convert.ToHexString(response)}");
            attempts.Add("  Parser: " + BatteryReportParser.DescribeWindowsFeature(response));
        }
        return percent;
    }
}

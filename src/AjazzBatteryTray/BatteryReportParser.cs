namespace AjazzBatteryTray;

/// <summary>Decodes the AJAZZ receiver's Windows HID status feature report.</summary>
public static class BatteryReportParser
{
    /// <summary>
    /// Recognize the shared GearHub F7 mouse status after the HID report ID.
    /// The response includes read/online flags and a mouse/keyboard slot.
    /// </summary>
    private static bool IsSharedF7MouseStatus(ReadOnlySpan<byte> report)
        => report.Length >= 10 && IsReplyId(report[0]) &&
            report[1] <= 1 && report[4] <= 1 &&
            report[5] <= 1 && report[6] <= 1 &&
            report[7] is 2 or 3 && report[9] <= 1;

    /// <summary>
    /// Report ID byte of a battery reply: 05 is echoed by the original
    /// request, 00 is used when reading the dock's unnumbered report
    /// (confirmed on the AJ159 dock under Linux, 2026-12-13).
    /// </summary>
    private static bool IsReplyId(byte id) => id is 0x05 or 0x00;

    /// <summary>
    /// Expose a mouse battery only while the mouse is online, can send
    /// and the radio is not starting. The "ready" flag (byte 1) is not
    /// required: a real AJ159 reply 00 00 00 5A 01 00 01 02 carried a
    /// correct fresh charge with that flag at zero.
    /// </summary>
    private static int? ParseSharedF7Mouse(ReadOnlySpan<byte> report)
    {
        if (report[5] != 0 || report[6] != 1 || report[9] != 0)
            return null;
        return report[3] is >= 1 and <= 100 ? report[3] : null;
    }

    /// <summary>Explain F7 rejection using visible flags, not a guessed level.</summary>
    private static string DescribeSharedF7Mouse(ReadOnlySpan<byte> report)
    {
        if (report[5] != 0)
            return report[3] is >= 1 and <= 100
                ? $"F7 mouse: asleep or offline; last known {report[3]}%"
                : "F7 mouse: asleep or offline; battery unverified";
        if (report[6] != 1) return "F7 mouse: cannot send; battery unverified";
        if (report[9] != 0) return "F7 mouse: RF boot active; battery unverified";
        if (report[3] == 0) return "F7 mouse: zero battery field; link/format unknown";
        if (report[3] > 100) return "F7 mouse: battery field out of range";
        return "accepted by gated F7 mouse parser";
    }

    /// <summary>Explain rejection without changing the legacy format.</summary>
    public static string DescribeWindowsFeature(ReadOnlySpan<byte> report)
    {
        if (report.Length < 4) return "short buffer";
        if (!IsReplyId(report[0])) return "unexpected report ID";
        if (IsSharedF7MouseStatus(report))
            return DescribeSharedF7Mouse(report);
        if (report[1] != 0 || report[2] != 0) return "unexpected status prefix";
        if (report[3] == 0) return "zero battery field; link/format unknown";
        if (report[3] > 100) return "battery field out of range";
        return "accepted by existing parser";
    }

    /// <summary>
    /// Parse documented shared F7 mouse status or the older short reply.
    /// Reject zero, sleeping, RF boot and unavailable battery states.
    /// </summary>
    public static int? ParseWindowsFeature(ReadOnlySpan<byte> report)
    {
        if (report.Length < 4 || !IsReplyId(report[0])) return null;
        if (IsSharedF7MouseStatus(report))
            return ParseSharedF7Mouse(report);
        if (report[1] != 0 || report[2] != 0) return null;
        return report[3] is >= 1 and <= 100 ? report[3] : null;
    }
}

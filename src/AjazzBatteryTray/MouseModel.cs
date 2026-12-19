namespace AjazzBatteryTray;

/// <summary>
/// Names the mouse behind an AJAZZ 8K dock from the mouse's own
/// "device identity" answer (question 0x8F).
/// </summary>
/// <remarks>
/// The AJ159 and AJ179 docks both report USB ID 3151:5007, so the dock
/// cannot say which mouse is paired with it. The mouse can: the first
/// two bytes of its identity answer are a model number (low byte
/// first). Seen on Linux: AJ159 "8f db 06 ...", AJ179 "8f 3c 07 ..."
/// (2026-12-13 and 2026-12-18, see docs/AJ179_PROTOCOL.md).
/// </remarks>
public static class MouseModel
{
    /// <summary>Read-only question "who are you".</summary>
    public const byte IdentityCommand = 0x8F;

    /// <summary>Asks the dock for the answer the mouse sent over the radio.</summary>
    public const byte FetchCommand = 0xFC;

    // Check byte of the identity question: 0xFF minus the command code.
    private const byte IdentityCheck = 0xFF - IdentityCommand;

    // Known model numbers and the names shown to the user.
    private static readonly Dictionary<int, string> Names = new()
    {
        [0x06DB] = "AJAZZ AJ159 APEX",
        [0x073C] = "AJAZZ AJ179 APEX",
    };

    /// <summary>Build the identity question for a feature report of <paramref name="length"/> bytes.</summary>
    public static byte[] IdentityRequest(int length)
    {
        byte[] report = new byte[length];
        report[1] = IdentityCommand;
        report[8] = IdentityCheck;
        return report;
    }

    /// <summary>Build the "give me the mouse answer" message (all other bytes zero).</summary>
    public static byte[] FetchRequest(int length)
    {
        byte[] report = new byte[length];
        report[1] = FetchCommand;
        return report;
    }

    /// <summary>
    /// True when an opened HID collection is the dock's command interface:
    /// vendor page FFFF usage 2, a usable feature report size, and USB ID
    /// 3151:5007. Checked again right before the identity question, because
    /// the dock can be unplugged or replaced between two openings.
    /// </summary>
    public static bool IsDockEndpoint(ushort usagePage, ushort usage,
        int featureLength, ushort? vendorId, ushort? productId)
        => usagePage == 0xFFFF && usage == 0x02 &&
           featureLength is >= 65 and <= 256 &&
           vendorId == 0x3151 && productId == 0x5007;

    /// <summary>True only for the exact identity question built above.</summary>
    public static bool IsIdentityRequest(ReadOnlySpan<byte> report)
        => report[1] == IdentityCommand && report[8] == IdentityCheck &&
           IsZero(report.Slice(2, 6)) && IsZero(report[9..]);

    /// <summary>
    /// True when the dock status says the mouse answer is ready
    /// (status byte 1 is 1, after the report ID in byte 0).
    /// </summary>
    public static bool IsDockReady(ReadOnlySpan<byte> status)
        => status.Length >= 10 && (status[0] is 0x00 or 0x05) && status[1] == 1;

    /// <summary>
    /// Read the model name from an identity answer.
    /// </summary>
    /// <returns>
    /// The model name, a generic name with the number for an unknown
    /// model, or null when the buffer is not an identity answer.
    /// </returns>
    public static string? Parse(ReadOnlySpan<byte> reply)
    {
        if (reply.Length < 4 || reply[0] is not (0x00 or 0x05) ||
            reply[1] != IdentityCommand)
            return null;
        int number = reply[2] | (reply[3] << 8);
        if (number == 0) return null;  // code repeated with no data
        return Names.TryGetValue(number, out string? name)
            ? name : $"AJAZZ mouse (model {number:X4})";
    }

    private static bool IsZero(ReadOnlySpan<byte> data)
    {
        foreach (byte value in data)
            if (value != 0) return false;
        return true;
    }
}

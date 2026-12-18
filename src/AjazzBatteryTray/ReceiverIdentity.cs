using System.Security.Cryptography;
using System.Text;

namespace AjazzBatteryTray;

/// <summary>Local-only receiver key; never include it in reports or logs.</summary>
public static class ReceiverIdentity
{
    public static string LocalKey(string path)
        => Convert.ToHexString(SHA256.HashData(
            Encoding.UTF8.GetBytes(path.ToUpperInvariant())));

    /// <summary>Keep the same primary receiver while present, independent of battery replies.</summary>
    public static string? SelectPrimary(string? current, IEnumerable<string> keys)
    {
        string? first = null;
        foreach (string key in keys)
        {
            if (current is not null && StringComparer.Ordinal.Equals(current, key))
                return current;
            if (first is null || StringComparer.Ordinal.Compare(key, first) < 0)
                first = key;
        }
        return first;
    }

    /// <summary>
    /// Label of a receiver: the mouse model when the mouse has named
    /// itself, otherwise a guess from the receiver's USB revision.
    /// </summary>
    public static string Label(ushort? revision, string? model)
        => model ?? Label(revision);

    /// <summary>Provisional labels based on the owner's observed USB revisions.</summary>
    public static string Label(ushort? revision) => revision switch
    {
        0x0300 => "AJAZZ AJ159 (rev. 0300)",
        0x0002 => "AJAZZ shared receiver (rev. 0002; model unverified)",
        ushort value => $"AJAZZ (rev. {value:X4})",
        _ => "AJAZZ (unknown revision)"
    };
}

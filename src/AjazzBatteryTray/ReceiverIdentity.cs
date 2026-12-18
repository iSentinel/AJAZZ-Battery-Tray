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

    /// <summary>
    /// Mouse model to keep for a receiver after one poll.
    /// </summary>
    /// <param name="known">Model shown until now, or null.</param>
    /// <param name="present">False when the receiver was not found in this poll.</param>
    /// <param name="revisionChanged">True when the dock under this key reports another USB revision.</param>
    /// <param name="reported">Model the mouse answered in this poll, or null.</param>
    /// <remarks>
    /// A removed receiver, or a different dock under the same key, may now
    /// hold another mouse, so its old model is dropped and the label goes
    /// back to "model unverified" until the mouse answers again. A poll
    /// that skipped this receiver (scheduled skip) keeps the known model.
    /// </remarks>
    public static string? KeptModel(string? known, bool present,
        bool revisionChanged, string? reported)
        => !present || revisionChanged ? reported : reported ?? known;

    /// <summary>Provisional labels based on the owner's observed USB revisions.</summary>
    public static string Label(ushort? revision) => revision switch
    {
        0x0300 => "AJAZZ AJ159 (rev. 0300)",
        0x0002 => "AJAZZ shared receiver (rev. 0002; model unverified)",
        ushort value => $"AJAZZ (rev. {value:X4})",
        _ => "AJAZZ (unknown revision)"
    };
}

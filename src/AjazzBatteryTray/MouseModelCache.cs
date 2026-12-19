namespace AjazzBatteryTray;

/// <summary>
/// Remembers which mouse model answered behind each receiver, so the
/// identity question is asked only once while the same dock stays plugged in.
/// </summary>
/// <remarks>
/// One entry per receiver key, together with the dock's USB revision.
/// Windows can give two docks on the same USB port the same path (and so
/// the same key); the revision is what tells them apart. An entry is used
/// only for the same known revision; any other or unknown revision drops it,
/// so a dock swapped A -> B -> A is asked again instead of reusing A's
/// old answer.
/// </remarks>
public sealed class MouseModelCache
{
    private readonly Dictionary<string, (ushort Revision, string Model)> _entries = new();

    /// <summary>
    /// Model remembered for this receiver at this revision, or null when
    /// the mouse has to be asked (nothing remembered, or another dock).
    /// </summary>
    public string? Lookup(string key, ushort? revision)
    {
        if (!_entries.TryGetValue(key, out var entry)) return null;
        if (revision == entry.Revision) return entry.Model;
        _entries.Remove(key);  // another or unknown dock under this key
        return null;
    }

    /// <summary>Remember an answer; nothing is kept when the revision is unknown.</summary>
    public void Remember(string key, ushort? revision, string model)
    {
        if (revision is ushort known) _entries[key] = (known, model);
    }

    /// <summary>Forget every receiver whose key was not found in this poll.</summary>
    public void ForgetMissing(IEnumerable<string> presentKeys)
    {
        HashSet<string> present = new(presentKeys);
        foreach (string key in _entries.Keys.ToArray())
            if (!present.Contains(key)) _entries.Remove(key);
    }
}

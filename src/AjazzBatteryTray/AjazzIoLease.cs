namespace AjazzBatteryTray;

/// <summary>
/// Lets only one copy of this program at a time talk to the AJAZZ devices:
/// the tray, its capture worker or a diagnostic started by hand.
/// Windows frees the lock by itself when its owner ends in any way.
/// </summary>
/// <remarks>Take and release it on the same thread. That thread may take it twice.</remarks>
internal sealed class AjazzIoLease : IDisposable
{
    private const string Name = "Local\\AJAZZBatteryTray_ApexVendorIo_v1";
    private readonly Mutex _mutex;

    private AjazzIoLease(Mutex mutex) => _mutex = mutex;

    /// <summary>Take the lock without waiting; null when another copy holds it.</summary>
    internal static AjazzIoLease? TryAcquire()
    {
        Mutex mutex = new(false, Name);
        bool acquired;
        try { acquired = mutex.WaitOne(0); }
        catch (AbandonedMutexException) { acquired = true; } // The last owner was ended by force.
        if (acquired) return new AjazzIoLease(mutex);
        mutex.Dispose();
        return null;
    }

    public void Dispose()
    {
        _mutex.ReleaseMutex();
        _mutex.Dispose();
    }
}

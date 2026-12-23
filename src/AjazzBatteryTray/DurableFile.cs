using System.Runtime.InteropServices;
using System.Security.Cryptography;
using Microsoft.Win32.SafeHandles;

namespace AjazzBatteryTray;

/// <summary>
/// File steps for the portable update. Each step is complete on the disk
/// before the next one starts, and a file that replaces another one does
/// so in one step: the target is always either the old or the new file.
/// </summary>
internal static class DurableFile
{
    private const uint ReplaceExisting = 0x1;
    private const uint WriteThrough = 0x8;
    private const uint GenericRead = 0x80000000;
    private const uint DeleteAccess = 0x00010000;
    private const uint ShareRead = 0x1;
    private const uint OpenExisting = 3;
    private const int FileRenameInfo = 3;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool MoveFileEx(string existing, string target, uint flags);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern SafeFileHandle CreateFileW(string name, uint access, uint share,
        IntPtr security, uint creation, uint flags, IntPtr template);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool SetFileInformationByHandle(SafeFileHandle file, int infoClass,
        IntPtr info, uint size);

    /// <summary>Write the stream to the file and make sure it is on the disk.</summary>
    public static void Write(string path, Stream content)
    {
        File.Delete(path); // a half-written file from an interrupted update
        using var target = new FileStream(path, FileMode.CreateNew, FileAccess.Write,
            FileShare.None, 81920, FileOptions.WriteThrough);
        content.CopyTo(target);
        target.Flush(true);
    }

    /// <summary>
    /// Copy a file so that the target is either missing or complete:
    /// write a temporary copy first, then put it in place in one step.
    /// </summary>
    public static void Copy(string source, string target)
    {
        string temporary = target + ".tmp";
        using (var input = File.OpenRead(source)) Write(temporary, input);
        Replace(temporary, target);
    }

    /// <summary>SHA-256 of a file.</summary>
    public static byte[] Hash(string path)
    {
        using var file = File.OpenRead(path);
        return SHA256.HashData(file);
    }

    /// <summary>
    /// Put <paramref name="source"/> in place of <paramref name="target"/> in one step.
    /// </summary>
    public static void Replace(string source, string target) =>
        Retry(() => MoveInOneStep(source, target));

    /// <summary>
    /// Put <paramref name="source"/> in place of <paramref name="target"/>
    /// only if its SHA-256 equals <paramref name="expected"/>. On Windows
    /// the file is opened so that nobody else can change, move or delete
    /// it, checked through that open handle and then moved through the
    /// same handle, so exactly the checked file is used.
    /// </summary>
    public static void ReplaceIfUnchanged(string source, string target, byte[] expected)
    {
        if (!OperatingSystem.IsWindows())
        {
            // Test runs on other systems: same order of steps without the lock.
            if (!CryptographicOperations.FixedTimeEquals(Hash(source), expected))
                throw new InvalidDataException("Staged update file was changed.");
            Replace(source, target);
            return;
        }
        using SafeFileHandle handle = CreateFileW(source, GenericRead | DeleteAccess, ShareRead,
            IntPtr.Zero, OpenExisting, 0, IntPtr.Zero);
        if (handle.IsInvalid)
            throw new IOException($"Could not open {source}.", Marshal.GetHRForLastWin32Error());
        using var locked = new FileStream(handle, FileAccess.Read);
        if (!CryptographicOperations.FixedTimeEquals(SHA256.HashData(locked), expected))
            throw new InvalidDataException("Staged update file was changed.");
        Retry(() => RenameByHandle(handle, target));
    }

    /// <summary>
    /// Try a file step again for about ten seconds while another program
    /// (for example a virus scanner, or Windows just after the tray has
    /// closed) still holds one of the files.
    /// </summary>
    private static void Retry(Action fileStep)
    {
        for (int attempt = 1; ; attempt++)
        {
            try
            {
                fileStep();
                return;
            }
            catch (IOException) when (attempt < 50)
            {
                Thread.Sleep(200);
            }
        }
    }

    private static void MoveInOneStep(string source, string target)
    {
        if (!OperatingSystem.IsWindows())
        {
            File.Move(source, target, overwrite: true); // rename(2) is one step
            return;
        }
        if (!MoveFileEx(source, target, ReplaceExisting | WriteThrough))
            throw new IOException($"Could not replace {target}.", Marshal.GetHRForLastWin32Error());
    }

    /// <summary>
    /// Rename the open file to <paramref name="target"/>, replacing it, in
    /// one step (FILE_RENAME_INFO). The offsets are those of 64-bit Windows:
    /// flags at 0, root folder handle at 8, name length at 16, name at 20.
    /// </summary>
    private static void RenameByHandle(SafeFileHandle handle, string target)
    {
        string name = Path.GetFullPath(target);
        int nameBytes = name.Length * sizeof(char);
        int size = 24 + nameBytes;
        IntPtr info = Marshal.AllocHGlobal(size);
        try
        {
            Marshal.Copy(new byte[size], 0, info, size);
            Marshal.WriteInt32(info, 0, 1);          // replace the target if it exists
            Marshal.WriteInt32(info, 16, nameBytes);
            Marshal.Copy(name.ToCharArray(), 0, info + 20, name.Length);
            if (!SetFileInformationByHandle(handle, FileRenameInfo, info, (uint)size))
                throw new IOException($"Could not replace {target}.", Marshal.GetHRForLastWin32Error());
        }
        finally
        {
            Marshal.FreeHGlobal(info);
        }
    }
}

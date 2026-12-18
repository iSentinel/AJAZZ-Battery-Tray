using System.Diagnostics;
using System.Net.Http;
using System.Security.Cryptography;

namespace AjazzBatteryTray;

/// <summary>
/// Downloads a newer release from GitHub, checks its SHA-256 sum and
/// replaces the running copy. Nothing runs until the user agrees to restart.
/// </summary>
public static class UpdateInstaller
{
    /// <summary>Release files are taken only from this fixed project address.</summary>
    public const string DownloadRoot =
        "https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/download/";

    /// <summary>Command-line switch for a freshly replaced portable copy.</summary>
    public const string AfterUpdateSwitch = "--after-update";

    /// <summary>Suffix of the old portable file kept until the new copy starts.</summary>
    public const string LeftoverSuffix = ".old";

    /// <summary>Suffix given to a new portable file that failed to start.</summary>
    public const string FailedSuffix = ".failed";

    /// <summary>
    /// Suffix of an empty marker file that exists while a new portable copy
    /// has not yet confirmed its start. If it is still there at the next
    /// normal start, the new copy must have crashed or been killed.
    /// </summary>
    public const string PendingSuffix = ".pending";

    /// <summary>
    /// A new portable copy must run this long before its start counts as
    /// confirmed and the backup of the old version is deleted.
    /// </summary>
    public const int ConfirmAfterMilliseconds = 10_000;

    // GitHub redirects release downloads to these hosts.
    private static readonly HashSet<string> TrustedHosts = new(StringComparer.OrdinalIgnoreCase)
    {
        "github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"
    };

    /// <summary>
    /// A verified file that is ready to be installed. <paramref name="Sha256"/>
    /// is checked again right before the file is used.
    /// </summary>
    public sealed record PreparedUpdate(string Tag, string ArtifactPath, bool InstalledCopy, byte[] Sha256);

    /// <summary>
    /// True when the program was installed with the setup wizard.
    /// The wizard always places its uninstaller next to the program.
    /// </summary>
    public static bool IsInstalledCopy(string exePath)
        => File.Exists(Path.Combine(Path.GetDirectoryName(exePath) ?? "", "unins000.exe"));

    /// <summary>Installed copies update through the setup file, portable ones by the EXE.</summary>
    public static string ArtifactName(bool installedCopy)
        => installedCopy ? LocalArtifactVerifier.SetupName : LocalArtifactVerifier.PortableName;

    /// <summary>Build the download address locally instead of trusting server data.</summary>
    public static Uri DownloadUri(string tag, string fileName)
    {
        if (ReleaseVersion.Parse(tag) is null)
            throw new InvalidDataException("Unsupported release tag.");
        return new Uri(DownloadRoot + Uri.EscapeDataString(tag) + "/" + Uri.EscapeDataString(fileName));
    }

    /// <summary>Only encrypted connections to GitHub hosts are accepted.</summary>
    public static bool IsTrustedDownloadHost(Uri? address)
        => address is not null && address.Scheme == Uri.UriSchemeHttps && TrustedHosts.Contains(address.Host);

    /// <summary>Download the release file and its checksum, then verify them.</summary>
    public static async Task<PreparedUpdate> PrepareAsync(string tag, string exePath,
        CancellationToken cancellationToken)
    {
        bool installedCopy = IsInstalledCopy(exePath);
        // A new folder with a random name inside the user's own
        // %LOCALAPPDATA%, which other users cannot write to.
        string folder = Path.Combine(Environment.GetFolderPath(
            Environment.SpecialFolder.LocalApplicationData), "AJAZZBatteryTray", "updates",
            Path.GetRandomFileName());
        Directory.CreateDirectory(folder);
        try
        {
            return await DownloadIntoAsync(folder, tag, installedCopy, cancellationToken)
                .ConfigureAwait(false);
        }
        catch
        {
            TryDeleteFolder(folder);
            throw;
        }
    }

    private static async Task<PreparedUpdate> DownloadIntoAsync(string folder, string tag,
        bool installedCopy, CancellationToken cancellationToken)
    {
        string artifactName = ArtifactName(installedCopy);
        string manifestName = LocalArtifactVerifier.ManifestName(artifactName)!;
        string artifactPath = Path.Combine(folder, artifactName);
        string manifestPath = Path.Combine(folder, manifestName);
        using var client = CreateClient();
        await DownloadAsync(client, DownloadUri(tag, manifestName), manifestPath,
            LocalArtifactVerifier.MaximumManifestBytes, cancellationToken).ConfigureAwait(false);
        await DownloadAsync(client, DownloadUri(tag, artifactName), artifactPath,
            LocalArtifactVerifier.MaximumArtifactBytes, cancellationToken).ConfigureAwait(false);
        // Read the checksum once and keep it in memory from here on.
        byte[] expected = UpdateRules.ExpectedChecksum(await File.ReadAllTextAsync(manifestPath,
            System.Text.Encoding.ASCII, cancellationToken).ConfigureAwait(false), artifactName)
            ?? throw new InvalidDataException("Invalid checksum file.");
        using (var artifact = File.OpenRead(artifactPath))
            if (!CryptographicOperations.FixedTimeEquals(SHA256.HashData(artifact), expected))
                throw new InvalidDataException("Downloaded file does not match its checksum.");
        FileLog.Write("INFO", $"Update {tag} downloaded and verified");
        return new PreparedUpdate(tag, artifactPath, installedCopy, expected);
    }

    /// <summary>Remove a download folder; a failure only leaves files in the user's folder.</summary>
    public static void TryDeleteFolder(string folder)
    {
        try { Directory.Delete(folder, true); }
        catch (Exception) { /* Locked or already gone. */ }
    }

    private static HttpClient CreateClient()
    {
        var handler = new HttpClientHandler { AllowAutoRedirect = true, UseCookies = false };
        var client = new HttpClient(handler) { Timeout = TimeSpan.FromMinutes(10) };
        client.DefaultRequestHeaders.UserAgent.ParseAdd("AJAZZBatteryTray-Updater/1.0");
        return client;
    }

    /// <summary>Save one file, refusing unknown hosts and files above the size limit.</summary>
    private static async Task DownloadAsync(HttpClient client, Uri address, string path,
        long maximumBytes, CancellationToken cancellationToken)
    {
        using var response = await client.GetAsync(address, HttpCompletionOption.ResponseHeadersRead,
            cancellationToken).ConfigureAwait(false);
        response.EnsureSuccessStatusCode();
        // After redirects the final address must still belong to GitHub.
        if (!IsTrustedDownloadHost(response.RequestMessage?.RequestUri))
            throw new InvalidDataException("Download was redirected to an unknown host.");
        if (response.Content.Headers.ContentLength > maximumBytes)
            throw new InvalidDataException("Download exceeds size limit.");
        using var source = await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false);
        using var target = new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.None);
        byte[] buffer = new byte[65536];
        int count;
        while ((count = await source.ReadAsync(buffer, cancellationToken).ConfigureAwait(false)) > 0)
        {
            if (target.Length + count > maximumBytes)
                throw new InvalidDataException("Download exceeds size limit.");
            await target.WriteAsync(buffer.AsMemory(0, count), cancellationToken).ConfigureAwait(false);
        }
    }

    /// <summary>
    /// Start installing the prepared update. Returns true when the current
    /// process must exit so the new version can take its place.
    /// </summary>
    /// <remarks>
    /// The file is opened so nobody can change it, its SHA-256 sum is checked
    /// once more, and only this checked copy is used. <paramref name="start"/>
    /// replaces <see cref="Process.Start(ProcessStartInfo)"/> in tests.
    /// </remarks>
    public static bool Apply(PreparedUpdate update, string exePath,
        Func<ProcessStartInfo, Process?>? start = null)
    {
        start ??= Process.Start;
        // FileShare.Read: other programs may read the file but not change or replace it.
        using var verified = new FileStream(update.ArtifactPath, FileMode.Open, FileAccess.Read,
            FileShare.Read);
        if (!CryptographicOperations.FixedTimeEquals(SHA256.HashData(verified), update.Sha256))
            throw new InvalidDataException("Update file changed after it was verified.");
        verified.Position = 0;
        if (update.InstalledCopy)
        {
            // Silent setup closes this program, installs and starts the new version.
            if (start(new ProcessStartInfo(update.ArtifactPath,
                    "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS /relaunch=1")
                { UseShellExecute = true }) is null)
                throw new InvalidOperationException("Setup did not start.");
            return true;
        }
        ReplacePortable(verified, exePath, start);
        return true;
    }

    /// <summary>
    /// Windows allows renaming a running program: keep the old file as a
    /// backup, write the checked new one in its place and start it. Any
    /// failure puts the old program back. An existing backup is never
    /// deleted here: it may be the last version known to work.
    /// </summary>
    private static void ReplacePortable(Stream verified, string exePath,
        Func<ProcessStartInfo, Process?> start)
    {
        string backup = exePath + LeftoverSuffix;
        if (File.Exists(backup))
            throw new InvalidOperationException("A backup from an earlier update still exists.");
        LoadAllLibraries();
        File.Move(exePath, backup);
        try
        {
            using (var target = new FileStream(exePath, FileMode.CreateNew, FileAccess.Write))
                verified.CopyTo(target);
            // Written before the start, so even a crash in the first moment is noticed.
            File.WriteAllText(exePath + PendingSuffix, "");
            if (start(new ProcessStartInfo(exePath, $"{AfterUpdateSwitch} {Environment.ProcessId}")
                { UseShellExecute = false }) is null)
                throw new InvalidOperationException("New version did not start.");
        }
        catch
        {
            File.Delete(exePath + PendingSuffix);
            File.Delete(exePath);
            File.Move(backup, exePath);
            throw;
        }
    }

    /// <summary>
    /// The portable EXE is one file that holds all program libraries, and
    /// .NET reads a library from that file the first time it is needed.
    /// Once the file is swapped, a library needed later (for example to
    /// start the new version or to show an error) would be read from the
    /// new file and fail. So every library is loaded before the swap.
    /// </summary>
    private static void LoadAllLibraries()
    {
        var seen = new HashSet<string>();
        var pending = new Stack<System.Reflection.Assembly>();
        pending.Push(typeof(UpdateInstaller).Assembly);
        while (pending.Count > 0)
        {
            foreach (var name in pending.Pop().GetReferencedAssemblies())
            {
                if (!seen.Add(name.FullName))
                    continue;
                try { pending.Push(System.Reflection.Assembly.Load(name)); }
                catch (Exception error) when (error is FileNotFoundException
                    or FileLoadException or BadImageFormatException)
                {
                    // Not part of this build (for example, a library for
                    // another system); it can never be needed here.
                }
            }
        }
    }

    /// <summary>
    /// Called by a new portable copy: wait until the old process has closed.
    /// The backup stays until <see cref="RemoveLeftover"/> confirms a good start.
    /// </summary>
    public static void WaitForOldProcess(string[] args)
    {
        if (args.Length == 2 && int.TryParse(args[1], out int oldProcessId))
        {
            try { Process.GetProcessById(oldProcessId).WaitForExit(30_000); }
            catch (ArgumentException) { /* The old process has already closed. */ }
        }
    }

    /// <summary>
    /// Called when a new portable copy failed before its start was confirmed:
    /// keep the failed file as <c>.failed</c>, put the backup back and start
    /// the old version. Returns false when there is no backup to restore.
    /// </summary>
    public static bool RollBackFailedStart(string exePath,
        Func<ProcessStartInfo, Process?>? start = null)
    {
        string backup = exePath + LeftoverSuffix;
        if (!File.Exists(backup)) return false;
        string failed = exePath + FailedSuffix;
        File.Delete(failed);
        File.Move(exePath, failed); // Allowed even while the failed copy still runs.
        File.Move(backup, exePath);
        File.Delete(exePath + PendingSuffix);
        FileLog.Write("WARN", "New version failed to start; previous version restored");
        (start ?? Process.Start)(new ProcessStartInfo(exePath) { UseShellExecute = false });
        return true;
    }

    /// <summary>
    /// True when an earlier start right after an update never confirmed
    /// itself (it crashed or was killed) and the old version is still there.
    /// Checked at a normal start; the caller then rolls back.
    /// </summary>
    public static bool StartWasNotConfirmed(string exePath) =>
        File.Exists(exePath + PendingSuffix) && File.Exists(exePath + LeftoverSuffix);

    /// <summary>
    /// Delete the old portable file once this copy has started successfully.
    /// If the new version fails to start, the user can rename
    /// <c>AJAZZBatteryTray.exe.old</c> back to <c>AJAZZBatteryTray.exe</c>.
    /// </summary>
    public static void RemoveLeftover(string exePath)
    {
        try
        {
            File.Delete(exePath + LeftoverSuffix);
            File.Delete(exePath + PendingSuffix);
        }
        catch (Exception) { /* Still locked or read-only; try again on next start. */ }
    }
}

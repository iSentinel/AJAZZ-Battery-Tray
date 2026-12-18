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
            start(new ProcessStartInfo(update.ArtifactPath,
                "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS /relaunch=1")
            { UseShellExecute = true });
            return true;
        }
        ReplacePortable(verified, exePath, start);
        return true;
    }

    /// <summary>
    /// Windows allows renaming a running program: keep the old file as a
    /// backup, write the checked new one in its place and start it. Any
    /// failure puts the old program back.
    /// </summary>
    private static void ReplacePortable(Stream verified, string exePath,
        Func<ProcessStartInfo, Process?> start)
    {
        string backup = exePath + LeftoverSuffix;
        File.Delete(backup); // Left by an earlier update that already started fine.
        File.Move(exePath, backup);
        try
        {
            using (var target = new FileStream(exePath, FileMode.CreateNew, FileAccess.Write))
                verified.CopyTo(target);
            if (start(new ProcessStartInfo(exePath, $"{AfterUpdateSwitch} {Environment.ProcessId}")
                { UseShellExecute = false }) is null)
                throw new InvalidOperationException("New version did not start.");
        }
        catch
        {
            File.Delete(exePath);
            File.Move(backup, exePath);
            throw;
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
    /// Delete the old portable file once this copy has started successfully.
    /// If the new version fails to start, the user can rename
    /// <c>AJAZZBatteryTray.exe.old</c> back to <c>AJAZZBatteryTray.exe</c>.
    /// </summary>
    public static void RemoveLeftover(string exePath)
    {
        try { File.Delete(exePath + LeftoverSuffix); }
        catch (Exception) { /* Still locked or read-only; try again on next start. */ }
    }
}

using System.Diagnostics;
using System.Net.Http;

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

    /// <summary>A verified file that is ready to be installed.</summary>
    public sealed record PreparedUpdate(string Tag, string ArtifactPath, bool InstalledCopy);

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
        string artifactName = ArtifactName(installedCopy);
        string manifestName = LocalArtifactVerifier.ManifestName(artifactName)!;
        // A separate folder per version keeps unrelated files apart.
        string folder = Path.Combine(Path.GetTempPath(), "AJAZZBatteryTray-update", tag);
        Directory.CreateDirectory(folder);
        string artifactPath = Path.Combine(folder, artifactName);
        string manifestPath = Path.Combine(folder, manifestName);
        using var client = CreateClient();
        await DownloadAsync(client, DownloadUri(tag, manifestName), manifestPath,
            LocalArtifactVerifier.MaximumManifestBytes, cancellationToken).ConfigureAwait(false);
        await DownloadAsync(client, DownloadUri(tag, artifactName), artifactPath,
            LocalArtifactVerifier.MaximumArtifactBytes, cancellationToken).ConfigureAwait(false);
        if (!await LocalArtifactVerifier.VerifyAsync(artifactPath, manifestPath, cancellationToken)
                .ConfigureAwait(false))
        {
            File.Delete(artifactPath);
            throw new InvalidDataException("Downloaded file does not match its checksum.");
        }
        FileLog.Write("INFO", $"Update {tag} downloaded and verified");
        return new PreparedUpdate(tag, artifactPath, installedCopy);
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
    public static bool Apply(PreparedUpdate update, string exePath)
    {
        if (update.InstalledCopy)
        {
            // Silent setup closes this program, installs and starts the new version.
            Process.Start(new ProcessStartInfo(update.ArtifactPath,
                "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /CLOSEAPPLICATIONS /relaunch=1")
            { UseShellExecute = true });
            return true;
        }
        // Windows allows renaming a running program, so swap the files in place.
        string leftover = exePath + LeftoverSuffix;
        File.Delete(leftover);
        File.Move(exePath, leftover);
        try { File.Move(update.ArtifactPath, exePath); }
        catch
        {
            File.Move(leftover, exePath);
            throw;
        }
        Process.Start(new ProcessStartInfo(exePath,
            $"{AfterUpdateSwitch} {Environment.ProcessId}") { UseShellExecute = false });
        return true;
    }

    /// <summary>
    /// Called by a new portable copy: wait until the old process has closed,
    /// then remove the old file left by <see cref="Apply"/>.
    /// </summary>
    public static void FinishAfterUpdate(string[] args, string exePath)
    {
        if (args.Length == 2 && int.TryParse(args[1], out int oldProcessId))
        {
            try { Process.GetProcessById(oldProcessId).WaitForExit(30_000); }
            catch (ArgumentException) { /* The old process has already closed. */ }
        }
        RemoveLeftover(exePath);
    }

    /// <summary>Delete the old portable file if an earlier update left it behind.</summary>
    public static void RemoveLeftover(string exePath)
    {
        try { File.Delete(exePath + LeftoverSuffix); }
        catch (Exception) { /* Still locked or read-only; try again on next start. */ }
    }
}

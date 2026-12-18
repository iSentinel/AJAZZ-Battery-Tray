using System.Windows.Forms;

namespace AjazzBatteryTray;

/// <summary>
/// Shared "download, ask, restart" step used by both the manual update
/// dialog and the automatic daily check.
/// </summary>
internal static class UpdateRestartPrompt
{
    /// <summary>
    /// Download and verify the release, then ask the user to restart.
    /// Returns true when the program should exit to finish the update.
    /// </summary>
    internal static async Task<bool> DownloadAndAskAsync(string tag, CancellationToken cancellationToken)
    {
        string exePath = Environment.ProcessPath
            ?? throw new InvalidOperationException("Program path is unknown.");
        var update = await UpdateInstaller.PrepareAsync(tag, exePath, cancellationToken);
        string folder = Path.GetDirectoryName(update.ArtifactPath)!;
        bool exiting = !cancellationToken.IsCancellationRequested && AskAndApply(update, exePath);
        // A started setup still reads its file, so keep the folder only then.
        if (!exiting || !update.InstalledCopy) UpdateInstaller.TryDeleteFolder(folder);
        return exiting;
    }

    private static bool AskAndApply(UpdateInstaller.PreparedUpdate update, string exePath)
    {
        var answer = MessageBox.Show(UiText.Format("Version {0} is downloaded and verified. Restart now to install it?", update.Tag),
            UiText.Get("Check for updates..."), MessageBoxButtons.YesNo, MessageBoxIcon.Question);
        if (answer != DialogResult.Yes) return false;
        try
        {
            return UpdateInstaller.Apply(update, exePath);
        }
        catch (Exception error)
        {
            // Typical reasons: the user declined the Windows permission prompt,
            // the program folder is read-only or the file changed after checking.
            FileLog.Write("WARN", "Update install failed", error);
            MessageBox.Show(UiText.Get("The update could not be installed. Download it from the release page."),
                UiText.Get("Check for updates..."), MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return false;
        }
    }
}

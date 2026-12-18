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
        if (cancellationToken.IsCancellationRequested) return false;
        var answer = MessageBox.Show(UiText.Format("Version {0} is downloaded and verified. Restart now to install it?", tag),
            UiText.Get("Check for updates..."), MessageBoxButtons.YesNo, MessageBoxIcon.Question);
        if (answer != DialogResult.Yes) return false;
        try
        {
            return UpdateInstaller.Apply(update, exePath);
        }
        catch (Exception error)
        {
            // Typical reasons: the user declined the Windows permission prompt
            // or the program folder is read-only.
            FileLog.Write("WARN", "Update install failed", error);
            MessageBox.Show(UiText.Get("The update could not be installed. Download it from the release page."),
                UiText.Get("Check for updates..."), MessageBoxButtons.OK, MessageBoxIcon.Warning);
            return false;
        }
    }
}

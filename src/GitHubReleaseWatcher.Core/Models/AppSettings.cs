namespace GitHubReleaseWatcher.Core.Models;

public enum AppThemeMode
{
    System,
    Light,
    Dark
}

public sealed class AppSettings
{
    public bool RunAtStartup { get; set; }
    public bool MinimizeToTrayOnClose { get; set; } = true;
    public int CheckIntervalMinutes { get; set; } = 30;
    public bool IncludePrereleases { get; set; }
    public AppThemeMode ThemeMode { get; set; } = AppThemeMode.System;
    public string ReleaseBrowserId { get; set; } = "system";

    public static readonly int[] AllowedIntervals = [15, 30, 60, 180, 360];

    public void Normalize()
    {
        if (!AllowedIntervals.Contains(CheckIntervalMinutes))
        {
            CheckIntervalMinutes = 30;
        }
    }
}

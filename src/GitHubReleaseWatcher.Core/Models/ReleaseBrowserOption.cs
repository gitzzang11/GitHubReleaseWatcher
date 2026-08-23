namespace GitHubReleaseWatcher.Core.Models;

public sealed record ReleaseBrowserOption(string Id, string DisplayName, string? ExecutablePath);

public sealed record ReleaseBrowserCandidate(
    string Id,
    string DisplayName,
    IReadOnlyList<string> ExecutablePaths);

public sealed record BrowserLaunchPlan(
    string FileName,
    IReadOnlyList<string> Arguments,
    bool UsesSystemDefault);

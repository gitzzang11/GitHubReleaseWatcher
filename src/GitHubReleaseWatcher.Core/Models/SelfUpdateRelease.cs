namespace GitHubReleaseWatcher.Core.Models;

public sealed record SelfUpdateAsset(string Name, string DownloadUrl);

public sealed record SelfUpdateRelease(
    string TagName,
    string HtmlUrl,
    bool IsDraft,
    bool IsPrerelease,
    IReadOnlyList<SelfUpdateAsset> Assets);

public sealed record SelfUpdateDecision(
    Version Version,
    string TagName,
    string ReleaseUrl,
    string InstallerName,
    string InstallerUrl,
    string ChecksumUrl);

public sealed record SelfUpdateResult(
    SelfUpdateResultKind Kind,
    SelfUpdateRelease? Release = null,
    string? FriendlyError = null);

public enum SelfUpdateResultKind
{
    Success,
    NotFound,
    RateLimited,
    Failed
}

public sealed record SelfUpdateDownloadResult(
    SelfUpdateDownloadKind Kind,
    string? InstallerPath = null,
    string? FriendlyError = null);

public enum SelfUpdateDownloadKind
{
    Verified,
    Failed
}

using GitHubReleaseWatcher.Core.Models;

namespace GitHubReleaseWatcher.Core.Services;

public static class SelfUpdatePolicy
{
    private const string InstallerPrefix = "GitHubReleaseWatcher-Setup-";
    private const string InstallerSuffix = ".exe";

    public static SelfUpdateDecision? Evaluate(Version currentVersion, SelfUpdateRelease release)
    {
        if (release.IsDraft || release.IsPrerelease || !TryParseTag(release.TagName, out var releaseVersion))
        {
            return null;
        }

        if (Normalize(releaseVersion).CompareTo(Normalize(currentVersion)) <= 0)
        {
            return null;
        }

        var installer = release.Assets.FirstOrDefault(asset => IsMatchingInstaller(asset.Name, releaseVersion));
        if (installer is null)
        {
            return null;
        }

        var checksum = release.Assets.FirstOrDefault(asset =>
            string.Equals(asset.Name, installer.Name + ".sha256", StringComparison.OrdinalIgnoreCase));
        if (checksum is null)
        {
            return null;
        }

        return new SelfUpdateDecision(
            releaseVersion,
            release.TagName,
            release.HtmlUrl,
            installer.Name,
            installer.DownloadUrl,
            checksum.DownloadUrl);
    }

    private static bool IsMatchingInstaller(string name, Version releaseVersion)
    {
        if (!name.StartsWith(InstallerPrefix, StringComparison.OrdinalIgnoreCase)
            || !name.EndsWith(InstallerSuffix, StringComparison.OrdinalIgnoreCase))
        {
            return false;
        }

        var versionText = name[InstallerPrefix.Length..^InstallerSuffix.Length];
        return Version.TryParse(versionText, out var assetVersion)
            && Normalize(assetVersion) == Normalize(releaseVersion);
    }

    private static bool TryParseTag(string tagName, out Version version)
    {
        var value = tagName.StartsWith('v') ? tagName[1..] : tagName;
        return Version.TryParse(value, out version!);
    }

    private static Version Normalize(Version version) => new(
        version.Major,
        version.Minor,
        Math.Max(0, version.Build),
        Math.Max(0, version.Revision));
}

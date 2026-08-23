using GitHubReleaseWatcher.Core.Models;

namespace GitHubReleaseWatcher.Core.Services;

public static class BrowserCatalogPolicy
{
    public static IReadOnlyList<ReleaseBrowserOption> CreateOptions(
        IEnumerable<ReleaseBrowserCandidate> candidates,
        Func<string, bool>? fileExists = null)
    {
        fileExists ??= File.Exists;
        var options = new List<ReleaseBrowserOption>
        {
            new(BrowserLaunchPolicy.SystemBrowserId, "Windows 기본 브라우저", null)
        };
        var knownPaths = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        foreach (var candidate in candidates)
        {
            var executablePath = candidate.ExecutablePaths
                .Where(path => !string.IsNullOrWhiteSpace(path) && fileExists(path))
                .Select(TryGetFullPath)
                .FirstOrDefault(path => path is not null && knownPaths.Add(path));
            if (executablePath is not null)
            {
                options.Add(new ReleaseBrowserOption(candidate.Id, candidate.DisplayName, executablePath));
            }
        }

        return options;
    }

    private static string? TryGetFullPath(string path)
    {
        try { return Path.GetFullPath(path); }
        catch (Exception ex) when (ex is ArgumentException or NotSupportedException or PathTooLongException)
        {
            return null;
        }
    }
}

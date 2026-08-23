using GitHubReleaseWatcher.Core.Models;

namespace GitHubReleaseWatcher.Core.Services;

public static class BrowserLaunchPolicy
{
    public const string SystemBrowserId = "system";

    public static BrowserLaunchPlan? Create(
        string? url,
        string? selectedBrowserId,
        IReadOnlyList<ReleaseBrowserOption> availableBrowsers)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri) || uri.Scheme != Uri.UriSchemeHttps)
        {
            return null;
        }

        var normalizedId = NormalizeBrowserId(selectedBrowserId, availableBrowsers);
        var selectedBrowser = availableBrowsers.FirstOrDefault(browser =>
            string.Equals(browser.Id, normalizedId, StringComparison.OrdinalIgnoreCase));
        if (selectedBrowser is null
            || normalizedId == SystemBrowserId
            || string.IsNullOrWhiteSpace(selectedBrowser.ExecutablePath))
        {
            return new BrowserLaunchPlan(uri.AbsoluteUri, [], UsesSystemDefault: true);
        }

        return new BrowserLaunchPlan(
            selectedBrowser.ExecutablePath,
            [uri.AbsoluteUri],
            UsesSystemDefault: false);
    }

    public static string NormalizeBrowserId(
        string? selectedBrowserId,
        IReadOnlyList<ReleaseBrowserOption> availableBrowsers)
    {
        var selectedBrowser = availableBrowsers.FirstOrDefault(browser =>
            string.Equals(browser.Id, selectedBrowserId, StringComparison.OrdinalIgnoreCase)
            && (browser.Id == SystemBrowserId || !string.IsNullOrWhiteSpace(browser.ExecutablePath)));
        return selectedBrowser?.Id ?? SystemBrowserId;
    }
}

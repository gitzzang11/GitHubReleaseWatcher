using System.Diagnostics;
using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Services;

namespace GitHubReleaseWatcher.Services;

public sealed class BrowserService
{
    private readonly BrowserCatalogService _catalog;

    public BrowserService(BrowserCatalogService catalog) => _catalog = catalog;

    public IReadOnlyList<ReleaseBrowserOption> GetAvailableBrowsers() => _catalog.GetAvailableBrowsers();

    public bool Open(string? url, string? selectedBrowserId)
    {
        var availableBrowsers = _catalog.GetAvailableBrowsers();
        var plan = BrowserLaunchPolicy.Create(url, selectedBrowserId, availableBrowsers);
        if (plan is null)
        {
            return false;
        }

        if (TryStart(plan))
        {
            return true;
        }

        var fallback = BrowserLaunchPolicy.Create(
            url,
            BrowserLaunchPolicy.SystemBrowserId,
            availableBrowsers);
        return !plan.UsesSystemDefault && fallback is not null && TryStart(fallback);
    }

    private static bool TryStart(BrowserLaunchPlan plan)
    {
        try
        {
            var startInfo = new ProcessStartInfo(plan.FileName) { UseShellExecute = true };
            foreach (var argument in plan.Arguments)
            {
                startInfo.ArgumentList.Add(argument);
            }

            using var process = Process.Start(startInfo);
            return process is not null;
        }
        catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or InvalidOperationException)
        {
            return false;
        }
    }
}

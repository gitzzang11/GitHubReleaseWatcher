using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Services;

namespace GitHubReleaseWatcher.Tests;

[TestClass]
public sealed class BrowserCatalogPolicyTests
{
    [TestMethod]
    public void KeepsSystemFirstAndIncludesOnlyExistingBrowsers()
    {
        var candidates = new[]
        {
            new ReleaseBrowserCandidate("edge", "Microsoft Edge", [@"C:\Browsers\edge.exe"]),
            new ReleaseBrowserCandidate("chrome", "Google Chrome", [@"C:\Missing\chrome.exe", @"C:\Browsers\chrome.exe"]),
            new ReleaseBrowserCandidate("firefox", "Mozilla Firefox", [@"C:\Missing\firefox.exe"])
        };

        var options = BrowserCatalogPolicy.CreateOptions(
            candidates,
            path => path.StartsWith(@"C:\Browsers\", StringComparison.Ordinal));

        Assert.HasCount(3, options);
        Assert.AreEqual(BrowserLaunchPolicy.SystemBrowserId, options[0].Id);
        Assert.AreEqual("edge", options[1].Id);
        Assert.AreEqual("chrome", options[2].Id);
        Assert.AreEqual(@"C:\Browsers\chrome.exe", options[2].ExecutablePath);
    }

    [TestMethod]
    public void DeduplicatesCandidatesThatResolveToTheSameExecutable()
    {
        var candidates = new[]
        {
            new ReleaseBrowserCandidate("chrome", "Google Chrome", [@"C:\Browsers\chrome.exe"]),
            new ReleaseBrowserCandidate("chrome-copy", "Chrome Copy", [@"c:\browsers\CHROME.exe"])
        };

        var options = BrowserCatalogPolicy.CreateOptions(candidates, _ => true);

        Assert.HasCount(2, options);
        Assert.AreEqual(BrowserLaunchPolicy.SystemBrowserId, options[0].Id);
        Assert.AreEqual("chrome", options[1].Id);
    }
}

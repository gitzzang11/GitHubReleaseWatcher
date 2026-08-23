using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Services;

namespace GitHubReleaseWatcher.Tests;

[TestClass]
public sealed class BrowserLaunchPolicyTests
{
    private static readonly ReleaseBrowserOption SystemBrowser = new(
        BrowserLaunchPolicy.SystemBrowserId,
        "Windows 기본 브라우저",
        null);

    private static readonly ReleaseBrowserOption Chrome = new(
        "chrome",
        "Google Chrome",
        @"C:\Browsers\chrome.exe");

    [TestMethod]
    public void CreatesExplicitBrowserPlanWithUrlAsSeparateArgument()
    {
        var plan = BrowserLaunchPolicy.Create(
            "https://github.com/owner/repository/releases/tag/v1.0.0",
            "chrome",
            [SystemBrowser, Chrome]);

        Assert.IsNotNull(plan);
        Assert.AreEqual(@"C:\Browsers\chrome.exe", plan.FileName);
        Assert.IsFalse(plan.UsesSystemDefault);
        Assert.HasCount(1, plan.Arguments);
        Assert.AreEqual("https://github.com/owner/repository/releases/tag/v1.0.0", plan.Arguments[0]);
    }

    [TestMethod]
    public void UsesWindowsDefaultWhenSystemIsSelected()
    {
        const string url = "https://github.com/owner/repository/releases/latest";

        var plan = BrowserLaunchPolicy.Create(url, BrowserLaunchPolicy.SystemBrowserId, [SystemBrowser, Chrome]);

        Assert.IsNotNull(plan);
        Assert.AreEqual(url, plan.FileName);
        Assert.IsTrue(plan.UsesSystemDefault);
        Assert.IsEmpty(plan.Arguments);
    }

    [TestMethod]
    public void FallsBackToWindowsDefaultWhenSavedBrowserIsUnavailable()
    {
        const string url = "https://github.com/owner/repository/releases/latest";

        var plan = BrowserLaunchPolicy.Create(url, "firefox", [SystemBrowser, Chrome]);

        Assert.IsNotNull(plan);
        Assert.AreEqual(url, plan.FileName);
        Assert.IsTrue(plan.UsesSystemDefault);
        Assert.AreEqual(BrowserLaunchPolicy.SystemBrowserId,
            BrowserLaunchPolicy.NormalizeBrowserId("firefox", [SystemBrowser, Chrome]));
    }

    [TestMethod]
    public void RejectsNonHttpsUrl()
    {
        Assert.IsNull(BrowserLaunchPolicy.Create(
            "file:///C:/Windows/System32/calc.exe",
            "chrome",
            [SystemBrowser, Chrome]));
    }

    [TestMethod]
    public void MatchesSavedBrowserIdWithoutCaseSensitivity()
    {
        Assert.AreEqual("chrome", BrowserLaunchPolicy.NormalizeBrowserId(
            "CHROME",
            [SystemBrowser, Chrome]));
    }
}

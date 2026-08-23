using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Services;

namespace GitHubReleaseWatcher.Tests;

[TestClass]
public sealed class SelfUpdatePolicyTests
{
    [TestMethod]
    public void SelectsNewerStableReleaseAndMatchingAssets()
    {
        var release = CreateRelease(
            "v1.0.4",
            "GitHubReleaseWatcher-Setup-1.0.4.0.exe",
            "GitHubReleaseWatcher-Setup-1.0.4.0.exe.sha256");

        var decision = SelfUpdatePolicy.Evaluate(new Version(1, 0, 3), release);

        Assert.IsNotNull(decision);
        Assert.AreEqual(new Version(1, 0, 4), decision.Version);
        Assert.AreEqual("https://github.com/download/installer", decision.InstallerUrl);
        Assert.AreEqual("https://github.com/download/checksum", decision.ChecksumUrl);
    }

    [TestMethod]
    [DataRow("v1.0.3")]
    [DataRow("v1.0.2")]
    [DataRow("not-a-version")]
    public void RejectsReleaseThatIsNotANewerVersion(string tagName)
    {
        var release = CreateRelease(
            tagName,
            "GitHubReleaseWatcher-Setup-1.0.3.0.exe",
            "GitHubReleaseWatcher-Setup-1.0.3.0.exe.sha256");

        Assert.IsNull(SelfUpdatePolicy.Evaluate(new Version(1, 0, 3), release));
    }

    [TestMethod]
    public void RejectsDraftOrPrerelease()
    {
        var draft = CreateRelease(
            "v1.0.4",
            "GitHubReleaseWatcher-Setup-1.0.4.0.exe",
            "GitHubReleaseWatcher-Setup-1.0.4.0.exe.sha256") with { IsDraft = true };
        var prerelease = draft with { IsDraft = false, IsPrerelease = true };

        Assert.IsNull(SelfUpdatePolicy.Evaluate(new Version(1, 0, 3), draft));
        Assert.IsNull(SelfUpdatePolicy.Evaluate(new Version(1, 0, 3), prerelease));
    }

    [TestMethod]
    public void RejectsMissingOrMismatchedChecksumAsset()
    {
        var release = CreateRelease(
            "v1.0.4",
            "GitHubReleaseWatcher-Setup-1.0.4.0.exe",
            "GitHubReleaseWatcher-Setup-9.9.9.0.exe.sha256");

        Assert.IsNull(SelfUpdatePolicy.Evaluate(new Version(1, 0, 3), release));
    }

    [TestMethod]
    public void IgnoresInstallerForADifferentVersion()
    {
        var release = CreateRelease(
            "v1.0.4",
            "GitHubReleaseWatcher-Setup-1.0.5.0.exe",
            "GitHubReleaseWatcher-Setup-1.0.5.0.exe.sha256");

        Assert.IsNull(SelfUpdatePolicy.Evaluate(new Version(1, 0, 3), release));
    }

    private static SelfUpdateRelease CreateRelease(string tagName, string installerName, string checksumName) =>
        new(
            tagName,
            "https://github.com/gitzzang11/GitHubReleaseWatcher/releases/latest",
            IsDraft: false,
            IsPrerelease: false,
            [
                new SelfUpdateAsset(installerName, "https://github.com/download/installer"),
                new SelfUpdateAsset(checksumName, "https://github.com/download/checksum")
            ]);
}

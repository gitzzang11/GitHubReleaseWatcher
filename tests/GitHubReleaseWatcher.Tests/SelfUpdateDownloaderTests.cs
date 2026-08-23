using System.Net;
using System.Security.Cryptography;
using System.Text;
using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Services;

namespace GitHubReleaseWatcher.Tests;

[TestClass]
public sealed class SelfUpdateDownloaderTests
{
    private string _root = null!;

    [TestInitialize]
    public void Initialize()
    {
        _root = Path.Combine(Path.GetTempPath(), "GitHubReleaseWatcher.Tests", Guid.NewGuid().ToString("N"));
    }

    [TestCleanup]
    public void Cleanup()
    {
        if (Directory.Exists(_root))
        {
            Directory.Delete(_root, true);
        }
    }

    [TestMethod]
    public async Task DownloadsInstallerWhenSha256Matches()
    {
        var installerBytes = Encoding.UTF8.GetBytes("verified installer content");
        var expectedHash = Convert.ToHexString(SHA256.HashData(installerBytes)).ToLowerInvariant();
        var handler = new DownloadHandler(installerBytes, $"{expectedHash}  GitHubReleaseWatcher-Setup-1.0.4.0.exe");

        var result = await new SelfUpdateDownloader(new HttpClient(handler), _root)
            .DownloadAndVerifyAsync(CreateDecision(), CancellationToken.None);

        Assert.AreEqual(SelfUpdateDownloadKind.Verified, result.Kind);
        Assert.IsTrue(File.Exists(result.InstallerPath));
        CollectionAssert.AreEqual(installerBytes, await File.ReadAllBytesAsync(result.InstallerPath!));
    }

    [TestMethod]
    public async Task RejectsInstallerWhenSha256DoesNotMatch()
    {
        var handler = new DownloadHandler(Encoding.UTF8.GetBytes("installer"), $"{new string('0', 64)}  installer.exe");

        var result = await new SelfUpdateDownloader(new HttpClient(handler), _root)
            .DownloadAndVerifyAsync(CreateDecision(), CancellationToken.None);

        Assert.AreEqual(SelfUpdateDownloadKind.Failed, result.Kind);
        Assert.IsFalse(Directory.Exists(_root) && Directory.EnumerateFiles(_root, "*.exe", SearchOption.AllDirectories).Any());
    }

    [TestMethod]
    public async Task RejectsMalformedChecksumWithoutDownloadingInstaller()
    {
        var handler = new DownloadHandler(Encoding.UTF8.GetBytes("installer"), "not-a-sha256");

        var result = await new SelfUpdateDownloader(new HttpClient(handler), _root)
            .DownloadAndVerifyAsync(CreateDecision(), CancellationToken.None);

        Assert.AreEqual(SelfUpdateDownloadKind.Failed, result.Kind);
        Assert.AreEqual(0, handler.InstallerRequests);
    }

    [TestMethod]
    public async Task RejectsRedirectToUntrustedHost()
    {
        var handler = new DownloadHandler(
            Encoding.UTF8.GetBytes("installer"),
            $"{new string('0', 64)}  installer.exe",
            finalChecksumUri: new Uri("https://evil.example/checksum"));

        var result = await new SelfUpdateDownloader(new HttpClient(handler), _root)
            .DownloadAndVerifyAsync(CreateDecision(), CancellationToken.None);

        Assert.AreEqual(SelfUpdateDownloadKind.Failed, result.Kind);
        Assert.AreEqual(0, handler.InstallerRequests);
    }

    [TestMethod]
    public async Task FollowsRedirectOnlyWhenTargetHostIsTrusted()
    {
        var installerBytes = Encoding.UTF8.GetBytes("redirected installer");
        var expectedHash = Convert.ToHexString(SHA256.HashData(installerBytes)).ToLowerInvariant();
        var handler = new TrustedRedirectHandler(installerBytes, expectedHash);

        var result = await new SelfUpdateDownloader(new HttpClient(handler), _root)
            .DownloadAndVerifyAsync(CreateDecision(), CancellationToken.None);

        Assert.AreEqual(SelfUpdateDownloadKind.Verified, result.Kind);
        Assert.IsTrue(handler.TrustedRedirectWasRequested);
    }

    [TestMethod]
    public async Task RejectsInstallerNameThatCanEscapeVersionDirectory()
    {
        var installerBytes = Encoding.UTF8.GetBytes("installer");
        var expectedHash = Convert.ToHexString(SHA256.HashData(installerBytes)).ToLowerInvariant();
        var handler = new DownloadHandler(installerBytes, expectedHash);
        var decision = CreateDecision() with { InstallerName = "..\\escaped.exe" };

        var result = await new SelfUpdateDownloader(new HttpClient(handler), _root)
            .DownloadAndVerifyAsync(decision, CancellationToken.None);

        Assert.AreEqual(SelfUpdateDownloadKind.Failed, result.Kind);
    }

    [TestMethod]
    public async Task DoesNotRequestAnUntrustedRedirectTarget()
    {
        var handler = new UntrustedRedirectHandler();

        var result = await new SelfUpdateDownloader(new HttpClient(handler), _root)
            .DownloadAndVerifyAsync(CreateDecision(), CancellationToken.None);

        Assert.AreEqual(SelfUpdateDownloadKind.Failed, result.Kind);
        Assert.IsFalse(handler.UntrustedHostWasRequested);
    }

    private static SelfUpdateDecision CreateDecision() => new(
        new Version(1, 0, 4),
        "v1.0.4",
        "https://github.com/gitzzang11/GitHubReleaseWatcher/releases/tag/v1.0.4",
        "GitHubReleaseWatcher-Setup-1.0.4.0.exe",
        "https://github.com/download/installer",
        "https://github.com/download/checksum");

    private sealed class DownloadHandler(
        byte[] installerBytes,
        string checksum,
        Uri? finalChecksumUri = null) : HttpMessageHandler
    {
        public int InstallerRequests { get; private set; }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            var isChecksum = request.RequestUri!.AbsoluteUri.EndsWith("checksum", StringComparison.Ordinal);
            if (!isChecksum)
            {
                InstallerRequests++;
            }

            var response = new HttpResponseMessage(HttpStatusCode.OK)
            {
                Content = isChecksum
                    ? new StringContent(checksum, Encoding.ASCII, "text/plain")
                    : new ByteArrayContent(installerBytes),
                RequestMessage = new HttpRequestMessage(
                    HttpMethod.Get,
                    isChecksum && finalChecksumUri is not null ? finalChecksumUri : request.RequestUri)
            };
            return Task.FromResult(response);
        }
    }

    private sealed class TrustedRedirectHandler(byte[] installerBytes, string checksum) : HttpMessageHandler
    {
        public bool TrustedRedirectWasRequested { get; private set; }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            var uri = request.RequestUri!;
            if (uri.AbsoluteUri.EndsWith("checksum", StringComparison.Ordinal))
            {
                return Task.FromResult(new HttpResponseMessage(HttpStatusCode.Redirect)
                {
                    Headers = { Location = new Uri("https://release-assets.githubusercontent.com/checksum-final") },
                    RequestMessage = request
                });
            }
            if (uri.Host == "release-assets.githubusercontent.com")
            {
                TrustedRedirectWasRequested = true;
                return Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK)
                {
                    Content = new StringContent(checksum, Encoding.ASCII, "text/plain"),
                    RequestMessage = request
                });
            }

            return Task.FromResult(new HttpResponseMessage(HttpStatusCode.OK)
            {
                Content = new ByteArrayContent(installerBytes),
                RequestMessage = request
            });
        }
    }

    private sealed class UntrustedRedirectHandler : HttpMessageHandler
    {
        public bool UntrustedHostWasRequested { get; private set; }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            if (request.RequestUri!.Host == "evil.example")
            {
                UntrustedHostWasRequested = true;
            }

            return Task.FromResult(new HttpResponseMessage(HttpStatusCode.Redirect)
            {
                Headers = { Location = new Uri("https://evil.example/checksum") },
                RequestMessage = request
            });
        }
    }
}

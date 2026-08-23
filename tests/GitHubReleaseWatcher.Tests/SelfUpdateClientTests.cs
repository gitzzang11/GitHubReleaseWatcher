using System.Net;
using System.Text;
using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Services;

namespace GitHubReleaseWatcher.Tests;

[TestClass]
public sealed class SelfUpdateClientTests
{
    [TestMethod]
    public async Task MapsLatestReleaseAndAssets()
    {
        var handler = new StubHandler(HttpStatusCode.OK, """
            {
              "tag_name":"v1.0.4",
              "html_url":"https://github.com/gitzzang11/GitHubReleaseWatcher/releases/tag/v1.0.4",
              "draft":false,
              "prerelease":false,
              "assets":[
                {"name":"GitHubReleaseWatcher-Setup-1.0.4.0.exe","browser_download_url":"https://github.com/download/installer"},
                {"name":"GitHubReleaseWatcher-Setup-1.0.4.0.exe.sha256","browser_download_url":"https://github.com/download/checksum"}
              ]
            }
            """);

        var result = await new SelfUpdateClient(new HttpClient(handler))
            .GetLatestReleaseAsync(null, CancellationToken.None);

        Assert.AreEqual(SelfUpdateResultKind.Success, result.Kind);
        Assert.AreEqual("v1.0.4", result.Release!.TagName);
        Assert.HasCount(2, result.Release.Assets);
        Assert.AreEqual(
            "https://api.github.com/repos/gitzzang11/GitHubReleaseWatcher/releases/latest",
            handler.RequestUri);
    }

    [TestMethod]
    public async Task SendsTokenWithoutExposingItInTheUrl()
    {
        var handler = new StubHandler(HttpStatusCode.NotFound, "{}");

        await new SelfUpdateClient(new HttpClient(handler))
            .GetLatestReleaseAsync("secret-token", CancellationToken.None);

        Assert.AreEqual("Bearer secret-token", handler.Authorization);
        Assert.DoesNotContain("secret-token", handler.RequestUri!);
    }

    [TestMethod]
    public async Task ReturnsFriendlyFailureForHttpError()
    {
        var handler = new StubHandler(HttpStatusCode.InternalServerError, "{}");

        var result = await new SelfUpdateClient(new HttpClient(handler))
            .GetLatestReleaseAsync(null, CancellationToken.None);

        Assert.AreEqual(SelfUpdateResultKind.Failed, result.Kind);
        Assert.IsNotNull(result.FriendlyError);
    }

    [TestMethod]
    public async Task ReturnsFriendlyFailureForInvalidJson()
    {
        var handler = new StubHandler(HttpStatusCode.OK, "not-json");

        var result = await new SelfUpdateClient(new HttpClient(handler))
            .GetLatestReleaseAsync(null, CancellationToken.None);

        Assert.AreEqual(SelfUpdateResultKind.Failed, result.Kind);
        Assert.IsNotNull(result.FriendlyError);
    }

    [TestMethod]
    public void SharesHttpClientWithRepositoryServiceWithoutDuplicatingApiVersionHeader()
    {
        var httpClient = new HttpClient(new StubHandler(HttpStatusCode.OK, "{}"));

        _ = new SelfUpdateClient(httpClient);
        _ = new GitHubService(httpClient);

        Assert.HasCount(1, httpClient.DefaultRequestHeaders.GetValues("X-GitHub-Api-Version"));
    }

    private sealed class StubHandler(HttpStatusCode statusCode, string content) : HttpMessageHandler
    {
        public string? RequestUri { get; private set; }
        public string? Authorization { get; private set; }

        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
        {
            RequestUri = request.RequestUri?.AbsoluteUri;
            Authorization = request.Headers.Authorization?.ToString();
            return Task.FromResult(new HttpResponseMessage(statusCode)
            {
                Content = new StringContent(content, Encoding.UTF8, "application/json")
            });
        }
    }
}

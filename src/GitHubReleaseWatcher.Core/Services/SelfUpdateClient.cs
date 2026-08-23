using System.Net;
using System.Net.Http.Headers;
using System.Text.Json;
using GitHubReleaseWatcher.Core.Models;

namespace GitHubReleaseWatcher.Core.Services;

public sealed class SelfUpdateClient : ISelfUpdateClient
{
    private const string LatestReleaseUrl =
        "https://api.github.com/repos/gitzzang11/GitHubReleaseWatcher/releases/latest";

    private readonly HttpClient _httpClient;

    public SelfUpdateClient(HttpClient httpClient)
    {
        _httpClient = httpClient;
        if (!_httpClient.DefaultRequestHeaders.UserAgent.Any())
        {
            _httpClient.DefaultRequestHeaders.UserAgent.ParseAdd("GitHubReleaseWatcher/1.0");
        }
        if (!_httpClient.DefaultRequestHeaders.Accept.Any())
        {
            _httpClient.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
        }
        if (!_httpClient.DefaultRequestHeaders.Contains("X-GitHub-Api-Version"))
        {
            _httpClient.DefaultRequestHeaders.Add("X-GitHub-Api-Version", "2022-11-28");
        }
        _httpClient.Timeout = TimeSpan.FromSeconds(20);
    }

    public async Task<SelfUpdateResult> GetLatestReleaseAsync(
        string? token,
        CancellationToken cancellationToken)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, LatestReleaseUrl);
        if (!string.IsNullOrWhiteSpace(token))
        {
            request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", token.Trim());
        }

        try
        {
            using var response = await _httpClient.SendAsync(
                request,
                HttpCompletionOption.ResponseHeadersRead,
                cancellationToken).ConfigureAwait(false);

            if (response.StatusCode == HttpStatusCode.NotFound)
            {
                return new SelfUpdateResult(SelfUpdateResultKind.NotFound, FriendlyError: "최신 앱 Release를 찾을 수 없습니다");
            }
            if (response.StatusCode == HttpStatusCode.TooManyRequests || IsRateLimited(response))
            {
                return new SelfUpdateResult(SelfUpdateResultKind.RateLimited, FriendlyError: "GitHub 요청 한도에 도달했습니다");
            }
            if (!response.IsSuccessStatusCode)
            {
                return new SelfUpdateResult(SelfUpdateResultKind.Failed, FriendlyError: "앱 업데이트 확인에 실패했습니다");
            }

            await using var stream = await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false);
            var dto = await JsonSerializer.DeserializeAsync<SelfUpdateReleaseDto>(
                stream,
                JsonOptions,
                cancellationToken).ConfigureAwait(false);
            if (dto is null || string.IsNullOrWhiteSpace(dto.TagName) || string.IsNullOrWhiteSpace(dto.HtmlUrl))
            {
                return new SelfUpdateResult(SelfUpdateResultKind.Failed, FriendlyError: "앱 Release 정보를 읽을 수 없습니다");
            }

            var assets = dto.Assets?
                .Where(asset => !string.IsNullOrWhiteSpace(asset.Name) && !string.IsNullOrWhiteSpace(asset.BrowserDownloadUrl))
                .Select(asset => new SelfUpdateAsset(asset.Name!, asset.BrowserDownloadUrl!))
                .ToList() ?? [];
            return new SelfUpdateResult(
                SelfUpdateResultKind.Success,
                new SelfUpdateRelease(dto.TagName, dto.HtmlUrl, dto.Draft, dto.Prerelease, assets));
        }
        catch (OperationCanceledException) when (!cancellationToken.IsCancellationRequested)
        {
            return new SelfUpdateResult(SelfUpdateResultKind.Failed, FriendlyError: "앱 업데이트 확인 시간이 초과됐습니다");
        }
        catch (HttpRequestException)
        {
            return new SelfUpdateResult(SelfUpdateResultKind.Failed, FriendlyError: "네트워크 연결을 확인해 주세요");
        }
        catch (JsonException)
        {
            return new SelfUpdateResult(SelfUpdateResultKind.Failed, FriendlyError: "앱 Release 정보를 읽을 수 없습니다");
        }
    }

    private static bool IsRateLimited(HttpResponseMessage response) =>
        response.StatusCode == HttpStatusCode.Forbidden
        && response.Headers.TryGetValues("X-RateLimit-Remaining", out var values)
        && values.FirstOrDefault() == "0";

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNameCaseInsensitive = true,
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower
    };

    private sealed class SelfUpdateReleaseDto
    {
        public string? TagName { get; set; }
        public string? HtmlUrl { get; set; }
        public bool Draft { get; set; }
        public bool Prerelease { get; set; }
        public List<SelfUpdateAssetDto>? Assets { get; set; }
    }

    private sealed class SelfUpdateAssetDto
    {
        public string? Name { get; set; }
        public string? BrowserDownloadUrl { get; set; }
    }
}

using System.Security.Cryptography;
using GitHubReleaseWatcher.Core.Models;

namespace GitHubReleaseWatcher.Core.Services;

public sealed class SelfUpdateDownloader
{
    private const int MaximumRedirects = 5;

    private static readonly HashSet<string> TrustedHosts = new(StringComparer.OrdinalIgnoreCase)
    {
        "github.com",
        "objects.githubusercontent.com",
        "release-assets.githubusercontent.com"
    };

    private readonly HttpClient _httpClient;
    private readonly string _updateRoot;

    public SelfUpdateDownloader(HttpClient httpClient, string updateRoot)
    {
        _httpClient = httpClient;
        _updateRoot = updateRoot;
        if (!_httpClient.DefaultRequestHeaders.UserAgent.Any())
        {
            _httpClient.DefaultRequestHeaders.UserAgent.ParseAdd("GitHubReleaseWatcher/1.0");
        }
    }

    public async Task<SelfUpdateDownloadResult> DownloadAndVerifyAsync(
        SelfUpdateDecision decision,
        CancellationToken cancellationToken)
    {
        if (!IsTrustedDownloadUrl(decision.InstallerUrl)
            || !IsTrustedDownloadUrl(decision.ChecksumUrl)
            || Path.GetFileName(decision.InstallerName) != decision.InstallerName
            || decision.InstallerName.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0)
        {
            return Failed("신뢰할 수 없는 업데이트 다운로드 주소입니다");
        }

        var versionDirectory = Path.Combine(_updateRoot, decision.Version.ToString());
        var installerPath = Path.Combine(versionDirectory, decision.InstallerName);
        var temporaryPath = installerPath + ".download";

        try
        {
            var expectedHash = await DownloadChecksumAsync(decision.ChecksumUrl, cancellationToken).ConfigureAwait(false);
            if (expectedHash is null)
            {
                return Failed("업데이트 체크섬을 확인할 수 없습니다");
            }

            Directory.CreateDirectory(versionDirectory);
            using (var response = await SendTrustedAsync(decision.InstallerUrl, cancellationToken).ConfigureAwait(false))
            {
                if (response is null)
                {
                    return Failed("신뢰할 수 없는 업데이트 다운로드 응답입니다");
                }
                if (!response.IsSuccessStatusCode)
                {
                    return Failed("업데이트 설치 파일을 다운로드하지 못했습니다");
                }

                await using var source = await response.Content.ReadAsStreamAsync(cancellationToken).ConfigureAwait(false);
                await using var destination = new FileStream(
                    temporaryPath,
                    FileMode.Create,
                    FileAccess.Write,
                    FileShare.None,
                    81920,
                    FileOptions.Asynchronous | FileOptions.SequentialScan);
                await source.CopyToAsync(destination, cancellationToken).ConfigureAwait(false);
            }

            await using (var installer = File.OpenRead(temporaryPath))
            {
                var actualHash = Convert.ToHexString(
                    await SHA256.HashDataAsync(installer, cancellationToken).ConfigureAwait(false));
                if (!string.Equals(actualHash, expectedHash, StringComparison.OrdinalIgnoreCase))
                {
                    File.Delete(temporaryPath);
                    return Failed("업데이트 설치 파일의 SHA-256이 일치하지 않습니다");
                }
            }

            File.Move(temporaryPath, installerPath, true);
            return new SelfUpdateDownloadResult(SelfUpdateDownloadKind.Verified, installerPath);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
            TryDelete(temporaryPath);
            throw;
        }
        catch (Exception ex) when (ex is HttpRequestException or IOException or UnauthorizedAccessException)
        {
            TryDelete(temporaryPath);
            return Failed("업데이트 설치 파일을 준비하지 못했습니다");
        }
    }

    private async Task<string?> DownloadChecksumAsync(string url, CancellationToken cancellationToken)
    {
        using var response = await SendTrustedAsync(url, cancellationToken).ConfigureAwait(false);
        if (response is null || !response.IsSuccessStatusCode)
        {
            return null;
        }

        var content = await response.Content.ReadAsStringAsync(cancellationToken).ConfigureAwait(false);
        var hash = content.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries).FirstOrDefault();
        return hash is { Length: 64 } && hash.All(Uri.IsHexDigit) ? hash : null;
    }

    private async Task<HttpResponseMessage?> SendTrustedAsync(string url, CancellationToken cancellationToken)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var currentUri))
        {
            return null;
        }

        for (var redirectCount = 0; redirectCount <= MaximumRedirects; redirectCount++)
        {
            if (!IsTrustedDownloadUrl(currentUri))
            {
                return null;
            }

            using var request = new HttpRequestMessage(HttpMethod.Get, currentUri);
            var response = await _httpClient.SendAsync(
                request,
                HttpCompletionOption.ResponseHeadersRead,
                cancellationToken).ConfigureAwait(false);
            if (response.RequestMessage?.RequestUri is not { } responseUri || !IsTrustedDownloadUrl(responseUri))
            {
                response.Dispose();
                return null;
            }

            if (!IsRedirect(response.StatusCode))
            {
                return response;
            }

            var location = response.Headers.Location;
            response.Dispose();
            if (location is null || redirectCount == MaximumRedirects)
            {
                return null;
            }

            currentUri = location.IsAbsoluteUri ? location : new Uri(currentUri, location);
        }

        return null;
    }

    private static bool IsRedirect(System.Net.HttpStatusCode statusCode) => statusCode is
        System.Net.HttpStatusCode.MovedPermanently
        or System.Net.HttpStatusCode.Redirect
        or System.Net.HttpStatusCode.RedirectMethod
        or System.Net.HttpStatusCode.TemporaryRedirect
        or System.Net.HttpStatusCode.PermanentRedirect;

    private static bool IsTrustedDownloadUrl(string value) =>
        Uri.TryCreate(value, UriKind.Absolute, out var uri) && IsTrustedDownloadUrl(uri);

    private static bool IsTrustedDownloadUrl(Uri uri) =>
        uri.Scheme == Uri.UriSchemeHttps && TrustedHosts.Contains(uri.Host);

    private static SelfUpdateDownloadResult Failed(string error) =>
        new(SelfUpdateDownloadKind.Failed, FriendlyError: error);

    private static void TryDelete(string path)
    {
        try { File.Delete(path); }
        catch { }
    }
}

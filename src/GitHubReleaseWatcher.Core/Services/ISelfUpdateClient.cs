using GitHubReleaseWatcher.Core.Models;

namespace GitHubReleaseWatcher.Core.Services;

public interface ISelfUpdateClient
{
    Task<SelfUpdateResult> GetLatestReleaseAsync(string? token, CancellationToken cancellationToken);
}

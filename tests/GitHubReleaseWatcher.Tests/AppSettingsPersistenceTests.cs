using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Storage;

namespace GitHubReleaseWatcher.Tests;

[TestClass]
public sealed class AppSettingsPersistenceTests
{
    [TestMethod]
    public async Task ReleaseBrowserDefaultsToSystemAndRoundTrips()
    {
        var directory = Path.Combine(Path.GetTempPath(), $"release-watcher-{Guid.NewGuid():N}");
        var path = Path.Combine(directory, "settings.json");

        try
        {
            var settings = new AppSettings();
            Assert.AreEqual("system", settings.ReleaseBrowserId);

            settings.ReleaseBrowserId = "firefox";
            var store = new AtomicJsonStore<AppSettings>(path);
            await store.SaveAsync(settings);

            var loaded = await store.LoadAsync();
            Assert.AreEqual("firefox", loaded.ReleaseBrowserId);
        }
        finally
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, recursive: true);
            }
        }
    }
}

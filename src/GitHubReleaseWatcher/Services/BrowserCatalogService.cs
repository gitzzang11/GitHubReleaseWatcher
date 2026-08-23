using System.IO;
using System.Security;
using Microsoft.Win32;
using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Services;

namespace GitHubReleaseWatcher.Services;

public sealed class BrowserCatalogService
{
    private static readonly BrowserDefinition[] BrowserDefinitions =
    [
        new("edge", "Microsoft Edge", "msedge.exe", [
            @"Microsoft\Edge\Application\msedge.exe"
        ]),
        new("chrome", "Google Chrome", "chrome.exe", [
            @"Google\Chrome\Application\chrome.exe"
        ]),
        new("firefox", "Mozilla Firefox", "firefox.exe", [
            @"Mozilla Firefox\firefox.exe"
        ]),
        new("brave", "Brave", "brave.exe", [
            @"BraveSoftware\Brave-Browser\Application\brave.exe"
        ])
    ];

    public IReadOnlyList<ReleaseBrowserOption> GetAvailableBrowsers()
    {
        var candidates = BrowserDefinitions.Select(definition => new ReleaseBrowserCandidate(
            definition.Id,
            definition.DisplayName,
            GetCandidatePaths(definition).ToList()));
        return BrowserCatalogPolicy.CreateOptions(candidates);
    }

    private static IEnumerable<string> GetCandidatePaths(BrowserDefinition definition)
    {
        foreach (var registryPath in GetRegistryAppPaths(definition.ExecutableName))
        {
            yield return registryPath;
        }

        foreach (var relativePath in definition.CommonRelativePaths)
        {
            foreach (var root in GetInstallRoots())
            {
                yield return Path.Combine(root, relativePath);
            }
        }
    }

    private static IEnumerable<string> GetRegistryAppPaths(string executableName)
    {
        const string appPathsRoot = @"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
        var paths = new List<string>();
        foreach (var hive in new[] { RegistryHive.CurrentUser, RegistryHive.LocalMachine })
        {
            foreach (var view in new[] { RegistryView.Registry64, RegistryView.Registry32 })
            {
                try
                {
                    using var baseKey = RegistryKey.OpenBaseKey(hive, view);
                    using var appKey = baseKey.OpenSubKey($@"{appPathsRoot}\{executableName}");
                    if (appKey?.GetValue(null) is string value && !string.IsNullOrWhiteSpace(value))
                    {
                        paths.Add(Environment.ExpandEnvironmentVariables(value.Trim().Trim('"')));
                    }
                }
                catch (Exception exception) when (exception is UnauthorizedAccessException
                    or SecurityException
                    or IOException)
                {
                    // A restricted registry view should not prevent the app from starting.
                }
            }
        }

        return paths;
    }

    private static IEnumerable<string> GetInstallRoots()
    {
        var roots = new[]
        {
            Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
            Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)
        };
        return roots.Where(root => !string.IsNullOrWhiteSpace(root)).Distinct(StringComparer.OrdinalIgnoreCase);
    }

    private sealed record BrowserDefinition(
        string Id,
        string DisplayName,
        string ExecutableName,
        IReadOnlyList<string> CommonRelativePaths);
}

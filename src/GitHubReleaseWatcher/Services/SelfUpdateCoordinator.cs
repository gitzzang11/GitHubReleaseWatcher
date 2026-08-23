using System.Diagnostics;
using System.IO;
using GitHubReleaseWatcher.Core.Models;
using GitHubReleaseWatcher.Core.Services;
using GitHubReleaseWatcher.ViewModels;

namespace GitHubReleaseWatcher.Services;

public sealed class SelfUpdateCoordinator
{
    private readonly ISelfUpdateClient _updateClient;
    private readonly SelfUpdateDownloader _downloader;
    private readonly DesktopSessionService _desktopSession;
    private readonly MainWindow _mainWindow;
    private readonly MainViewModel _mainViewModel;
    private readonly FileLogger _logger;
    private readonly Action _exitApplication;

    public SelfUpdateCoordinator(
        ISelfUpdateClient updateClient,
        SelfUpdateDownloader downloader,
        DesktopSessionService desktopSession,
        MainWindow mainWindow,
        MainViewModel mainViewModel,
        FileLogger logger,
        Action exitApplication)
    {
        _updateClient = updateClient;
        _downloader = downloader;
        _desktopSession = desktopSession;
        _mainWindow = mainWindow;
        _mainViewModel = mainViewModel;
        _logger = logger;
        _exitApplication = exitApplication;
    }

    public async Task CheckAndInstallAsync(CancellationToken cancellationToken)
    {
        try
        {
            var result = await _updateClient.GetLatestReleaseAsync(
                _mainViewModel.GitHubToken,
                cancellationToken);
            if (result.Kind != SelfUpdateResultKind.Success || result.Release is null)
            {
                await _logger.InfoAsync($"앱 업데이트 확인 건너뜀: {result.FriendlyError ?? result.Kind.ToString()}");
                return;
            }

            var currentVersion = typeof(App).Assembly.GetName().Version ?? new Version(0, 0, 0);
            var decision = SelfUpdatePolicy.Evaluate(currentVersion, result.Release);
            if (decision is null)
            {
                await _logger.InfoAsync($"앱이 최신 버전입니다: {currentVersion}");
                return;
            }

            await WaitForInteractiveDesktopAsync(cancellationToken);
            _mainWindow.ShowAndActivate();
            if (!ConfirmUpdate(decision))
            {
                await _logger.InfoAsync($"사용자가 앱 업데이트를 나중으로 미룸: {decision.TagName}");
                return;
            }

            var download = await DownloadUpdateAsync(decision, cancellationToken);
            if (download.Kind != SelfUpdateDownloadKind.Verified || string.IsNullOrWhiteSpace(download.InstallerPath))
            {
                await ShowDownloadFailureAsync(download.FriendlyError);
                return;
            }

            if (!StartInstaller(download.InstallerPath))
            {
                _mainViewModel.SetBannerMessage("업데이트 설치 프로그램을 시작하지 못했습니다");
                await _logger.ErrorAsync("앱 업데이트 설치 프로그램 시작 실패");
                return;
            }

            await _logger.InfoAsync($"앱 업데이트 설치 프로그램 시작 완료: {decision.TagName}");
            _exitApplication();
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            await _logger.ErrorAsync("앱 자동 업데이트 처리 실패", ex);
        }
    }

    private bool ConfirmUpdate(SelfUpdateDecision decision)
    {
        var answer = System.Windows.MessageBox.Show(
            _mainWindow,
            $"GitHub Release Watcher {decision.Version} 버전을 사용할 수 있습니다.\n\n" +
            "지금 다운로드하고 업데이트할까요?",
            "앱 업데이트",
            System.Windows.MessageBoxButton.YesNo,
            System.Windows.MessageBoxImage.Information,
            System.Windows.MessageBoxResult.No);
        return answer == System.Windows.MessageBoxResult.Yes;
    }

    private async Task<SelfUpdateDownloadResult> DownloadUpdateAsync(
        SelfUpdateDecision decision,
        CancellationToken cancellationToken)
    {
        _mainViewModel.SetBannerMessage($"GitHub Release Watcher {decision.Version} 업데이트 다운로드 중…");
        await _logger.InfoAsync($"앱 업데이트 다운로드 시작: {decision.TagName}");
        return await _downloader.DownloadAndVerifyAsync(decision, cancellationToken);
    }

    private async Task ShowDownloadFailureAsync(string? friendlyError)
    {
        var error = friendlyError ?? "업데이트 파일을 준비하지 못했습니다";
        _mainViewModel.SetBannerMessage(error);
        await _logger.ErrorAsync($"앱 업데이트 다운로드 실패: {error}");
        System.Windows.MessageBox.Show(
            _mainWindow,
            error,
            "앱 업데이트",
            System.Windows.MessageBoxButton.OK,
            System.Windows.MessageBoxImage.Warning);
    }

    private async Task WaitForInteractiveDesktopAsync(CancellationToken cancellationToken)
    {
        while (!_desktopSession.IsDesktopAvailable)
        {
            await Task.Delay(TimeSpan.FromSeconds(1), cancellationToken);
        }
    }

    private static bool StartInstaller(string installerPath)
    {
        try
        {
            using var process = Process.Start(new ProcessStartInfo(installerPath)
            {
                UseShellExecute = true,
                WorkingDirectory = Path.GetDirectoryName(installerPath)
            });
            return process is not null;
        }
        catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or InvalidOperationException)
        {
            return false;
        }
    }
}

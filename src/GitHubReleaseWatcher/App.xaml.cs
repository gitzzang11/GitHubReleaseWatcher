using System.Net.Http;
using System.Windows;
using System.Windows.Threading;
using GitHubReleaseWatcher.Core.Services;
using GitHubReleaseWatcher.Services;
using GitHubReleaseWatcher.ViewModels;

namespace GitHubReleaseWatcher;

public partial class App : System.Windows.Application
{
    private FileLogger? _logger;
    private ThemeService? _themeService;
    private DesktopSessionService? _desktopSessionService;
    private NotificationService? _notificationService;
    private TrayService? _trayService;
    private ReleaseMonitorService? _monitorService;
    private HttpClient? _httpClient;
    private HttpClient? _downloadHttpClient;
    private BrowserService? _browserService;
    private MainWindow? _mainWindow;
    private MainViewModel? _mainViewModel;
    private SelfUpdateCoordinator? _selfUpdateCoordinator;
    private Mutex? _singleInstanceMutex;
    private EventWaitHandle? _showWindowEvent;
    private RegisteredWaitHandle? _showWindowRegistration;
    private bool _ownsSingleInstanceMutex;
    private bool _exiting;
    private readonly CancellationTokenSource _exitCancellation = new();

    private async void OnStartup(object sender, StartupEventArgs e)
    {
        _showWindowEvent = new EventWaitHandle(
            false,
            EventResetMode.AutoReset,
            @"Local\GitHubReleaseWatcher.ShowWindow.A0D24D99-36D5-4D1A-82BE-018F67B92C3D");
        _singleInstanceMutex = new Mutex(
            true,
            @"Local\GitHubReleaseWatcher.A0D24D99-36D5-4D1A-82BE-018F67B92C3D",
            out _ownsSingleInstanceMutex);
        if (!_ownsSingleInstanceMutex)
        {
            // 시작 프로그램의 백그라운드 실행은 기존 인스턴스를 방해하지 않는다.
            // 사용자가 바로가기 등으로 직접 실행한 경우에는 기존 창을 앞으로 가져온다.
            if (!e.Args.Contains("--background", StringComparer.OrdinalIgnoreCase))
            {
                _showWindowEvent.Set();
            }
            Shutdown();
            return;
        }

        DispatcherUnhandledException += OnDispatcherUnhandledException;
        AppDomain.CurrentDomain.UnhandledException += OnUnhandledException;
        TaskScheduler.UnobservedTaskException += OnUnobservedTaskException;

        var paths = new AppPaths();
        _logger = new FileLogger(paths.LogFile);
        await _logger.InfoAsync("앱 시작");

        _themeService = new ThemeService();
        _desktopSessionService = new DesktopSessionService(Dispatcher, _logger);
        _trayService = new TrayService();
        _browserService = new BrowserService(new BrowserCatalogService());
        _notificationService = new NotificationService(_logger, _desktopSessionService, _trayService);
        _notificationService.Register();
        _notificationService.ReleaseRequested += OnReleaseRequested;
        _httpClient = new HttpClient();
        _downloadHttpClient = new HttpClient(new HttpClientHandler { AllowAutoRedirect = false });

        var storage = new AppStorageService(paths, _logger);
        _mainViewModel = new MainViewModel(
            new GitHubService(_httpClient),
            storage,
            new CredentialTokenStore(),
            new StartupService(),
            _notificationService,
            _browserService,
            _logger,
            _themeService);
        await _mainViewModel.InitializeAsync();

        _mainWindow = new MainWindow(_mainViewModel);
        MainWindow = _mainWindow;
        _selfUpdateCoordinator = new SelfUpdateCoordinator(
            new SelfUpdateClient(_httpClient),
            new SelfUpdateDownloader(_downloadHttpClient, paths.UpdatesRoot),
            _desktopSessionService,
            _mainWindow,
            _mainViewModel,
            _logger,
            ExitApplication);
        _showWindowRegistration = ThreadPool.RegisterWaitForSingleObject(
            _showWindowEvent,
            (_, _) => Dispatcher.BeginInvoke(_mainWindow.ShowAndActivate),
            null,
            Timeout.Infinite,
            false);
        _trayService.OpenRequested += () => Dispatcher.Invoke(_mainWindow.ShowAndActivate);
        _trayService.CheckRequested += () => Dispatcher.Invoke(() => _mainViewModel.CheckAllCommand.Execute(null));
        _trayService.ExitRequested += () => Dispatcher.Invoke(ExitApplication);

        _monitorService = new ReleaseMonitorService(() => Dispatcher.InvokeAsync(
            () => _mainViewModel.CheckAllAsync(true)).Task.Unwrap());
        StartMonitor();
        _mainViewModel.CheckIntervalChanged += StartMonitor;

        if (!e.Args.Contains("--background", StringComparer.OrdinalIgnoreCase))
        {
            _mainWindow.Show();
        }

        _ = _selfUpdateCoordinator.CheckAndInstallAsync(_exitCancellation.Token);

        // 주기 타이머를 기다리지 않고 앱이 시작된 직후 한 번 확인한다.
        await _mainViewModel.CheckAllAsync(true);

        if (e.Args.Contains("--test-notification", StringComparer.OrdinalIgnoreCase))
        {
            var result = _notificationService.ShowTest();
            await _logger.InfoAsync($"명령줄 테스트 알림 결과: {result}");
        }
    }

    private void StartMonitor()
    {
        if (_mainViewModel is null || _monitorService is null) return;
        _monitorService.Start(TimeSpan.FromMinutes(_mainViewModel.CheckIntervalMinutes));
    }

    private void OnReleaseRequested(string url)
    {
        Dispatcher.BeginInvoke(() =>
        {
            if (_mainViewModel is null)
            {
                _browserService?.Open(url, null);
                return;
            }

            _ = _mainViewModel.OpenReleaseFromNotificationAsync(url);
        });
    }

    private void ExitApplication()
    {
        if (_exiting) return;
        _exiting = true;
        _mainWindow?.Exit();
        Shutdown();
    }

    private async void OnExit(object sender, ExitEventArgs e)
    {
        _exitCancellation.Cancel();
        _showWindowRegistration?.Unregister(null);
        _monitorService?.Dispose();
        _trayService?.Dispose();
        _notificationService?.Dispose();
        _desktopSessionService?.Dispose();
        _themeService?.Dispose();
        _downloadHttpClient?.Dispose();
        _httpClient?.Dispose();
        if (_logger is not null) await _logger.InfoAsync("앱 종료");
        if (_ownsSingleInstanceMutex)
        {
            _singleInstanceMutex?.ReleaseMutex();
        }
        _singleInstanceMutex?.Dispose();
        _showWindowEvent?.Dispose();
        _exitCancellation.Dispose();
    }

    private void OnDispatcherUnhandledException(object sender, DispatcherUnhandledExceptionEventArgs e)
    {
        if (_logger is not null) _ = _logger.ErrorAsync("처리되지 않은 UI 예외", e.Exception);
        System.Windows.MessageBox.Show("예상하지 못한 문제가 발생했습니다. 앱은 계속 실행됩니다.", "GitHub Release Watcher", MessageBoxButton.OK, MessageBoxImage.Warning);
        e.Handled = true;
    }

    private void OnUnhandledException(object sender, UnhandledExceptionEventArgs e)
    {
        if (_logger is not null && e.ExceptionObject is Exception ex) _ = _logger.ErrorAsync("처리되지 않은 앱 예외", ex);
    }

    private void OnUnobservedTaskException(object? sender, UnobservedTaskExceptionEventArgs e)
    {
        if (_logger is not null) _ = _logger.ErrorAsync("관찰되지 않은 작업 예외", e.Exception);
        e.SetObserved();
    }
}

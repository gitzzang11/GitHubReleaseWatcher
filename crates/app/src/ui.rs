//! Connects the controller to the window, to Windows and to background threads.

use std::cell::{Cell, OnceCell, RefCell};
use std::io;
use std::path::Path;
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Local};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use uuid::Uuid;
use watcher_core::browsers::Browser;
use watcher_core::installed::Program;
use watcher_core::model::{CHECK_INTERVALS, Repository, RepositoryStatus, Settings, ThemeMode};
use watcher_core::notes::Line;
use watcher_core::self_update::{self, Update};
use watcher_core::{github, store, text};

use crate::controller::{Controller, Delivery, Event, Fetch, Host, Notice, Row, View};
use crate::identity::Identity;
use crate::logger::Logger;
use crate::win::http::WinHttp;
use crate::win::shell::{self, Shell, ShellEvent};
use crate::win::toast::{Toast, Toasts};
use crate::win::{browser, credential, programs, startup, window};
use crate::{App, MainWindow, NoteLine, NoteStyle, RepositoryRow, Status, Theme};

const WINDOW_SIZE: (f32, f32) = (820.0, 720.0);
/// How often to look for an unlocked desktop while something waits for it.
const DESKTOP_POLL: Duration = Duration::from_secs(2);
const THEMES: [(ThemeMode, &str); 3] = [
    (ThemeMode::System, "시스템 기본"),
    (ThemeMode::Light, "라이트 모드"),
    (ThemeMode::Dark, "다크 모드"),
];

thread_local! {
    static CONTROLLER: RefCell<Option<Controller<Desktop>>> = const { RefCell::new(None) };
}

/// Queues an event from any thread. It is handled on the UI thread, never inside another event.
pub fn send(event: Event) {
    // This fails only when the program is already ending.
    let _ = slint::invoke_from_event_loop(move || {
        CONTROLLER.with_borrow_mut(|slot| {
            if let Some(controller) = slot {
                controller.handle(event);
                let view = controller.view();
                controller.host.render(view);
            }
        });
    });
}

pub struct Desktop {
    window: MainWindow,
    rows: Rc<VecModel<RepositoryRow>>,
    browsers: Vec<Browser>,
    identity: Arc<Identity>,
    logger: Arc<Logger>,
    shell: Shell,
    toasts: Option<Toasts>,
    /// Opened when the tray balloon is clicked.
    balloon_url: RefCell<String>,
    theme: Cell<ThemeMode>,
    placed: OnceCell<()>,
    schedule: Timer,
    desktop_poll: Timer,
}

impl Desktop {
    pub fn new(
        window: MainWindow,
        identity: Arc<Identity>,
        logger: Arc<Logger>,
    ) -> io::Result<Self> {
        let toasts = match Toasts::register(&identity, |url| send(Event::NotificationClicked(url)))
        {
            Ok(toasts) => {
                logger.info("Windows 알림 등록 완료");
                Some(toasts)
            }
            Err(error) => {
                logger.error(&format!(
                    "Windows 알림 등록 실패: 트레이 알림으로 전환 | {error}"
                ));
                None
            }
        };
        let rows = Rc::new(VecModel::default());
        let browsers = browser::installed();
        let texts = |items: Vec<String>| -> ModelRc<SharedString> {
            ModelRc::new(
                items
                    .into_iter()
                    .map(SharedString::from)
                    .collect::<VecModel<_>>(),
            )
        };
        let app = window.global::<App>();
        app.set_version(concat!("v", env!("CARGO_PKG_VERSION")).into());
        app.set_repositories(ModelRc::from(rows.clone()));
        app.set_themes(texts(THEMES.map(|(_, name)| name.to_owned()).to_vec()));
        app.set_intervals(texts(CHECK_INTERVALS.map(text::interval).to_vec()));
        app.set_browsers(texts(
            browsers.iter().map(|item| item.name.to_owned()).collect(),
        ));
        connect(&window);
        Ok(Self {
            shell: Shell::create(on_shell_event)?,
            window,
            rows,
            browsers,
            identity,
            logger,
            toasts,
            balloon_url: RefCell::default(),
            theme: Cell::default(),
            placed: OnceCell::new(),
            schedule: Timer::default(),
            desktop_poll: Timer::default(),
        })
    }

    fn settings_file(&self) -> std::path::PathBuf {
        self.identity.data.join("settings.json")
    }

    fn repositories_file(&self) -> std::path::PathBuf {
        self.identity.data.join("repositories.json")
    }

    fn deliver(&self, toast: &Toast) -> Delivery {
        match &self.toasts {
            Some(toasts) if !toasts.enabled() => Delivery::Disabled,
            Some(toasts) => match toasts.show(toast) {
                Ok(()) => Delivery::Delivered,
                Err(error) => {
                    self.logger.error(&format!("알림 표시 실패 | {error}"));
                    Delivery::Failed
                }
            },
            None => {
                self.balloon_url
                    .replace(toast.url.unwrap_or_default().to_owned());
                if self.shell.balloon(toast.title, toast.text) {
                    Delivery::Delivered
                } else {
                    Delivery::Failed
                }
            }
        }
    }

    fn render(&self, view: View) {
        for (index, row) in view.rows.iter().enumerate() {
            let row = slint_row(row);
            match self.rows.row_data(index) {
                Some(shown) if shown == row => {}
                Some(_) => self.rows.set_row_data(index, row),
                None => self.rows.push(row),
            }
        }
        while self.rows.row_count() > view.rows.len() {
            self.rows.remove(self.rows.row_count() - 1);
        }
        let app = self.window.global::<App>();
        app.set_summary(view.summary.into());
        app.set_last_check(view.last_check.into());
        app.set_checking(view.checking);
        app.set_input_error(view.input_error.into());
        app.set_banner(view.banner.into());
        app.set_settings_open(view.settings_open);
        if let Some(dialog) = &view.dialog {
            app.set_dialog_title(dialog.title.as_str().into());
            app.set_dialog_message(dialog.message.as_str().into());
            app.set_dialog_question(dialog.question);
            app.set_dialog_yes(dialog.yes.into());
            app.set_dialog_no(dialog.no.into());
            let notes: Vec<NoteLine> = dialog.notes.iter().map(slint_line).collect();
            app.set_dialog_notes(ModelRc::new(VecModel::from(notes)));
            // Replacing an unchanged list would take the keyboard focus from its row.
            let shown = app.get_dialog_choices();
            if !shown
                .iter()
                .eq(dialog.choices.iter().map(SharedString::from))
            {
                let choices: Vec<SharedString> =
                    dialog.choices.iter().map(SharedString::from).collect();
                app.set_dialog_choices(ModelRc::new(VecModel::from(choices)));
            }
        }
        app.set_dialog_open(view.dialog.is_some());
    }

    fn follow_system_theme(&self) {
        let dark = match self.theme.get() {
            ThemeMode::System => window::system_uses_dark_theme(),
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        };
        self.window.global::<Theme>().set_dark(dark);
    }
}

fn slint_line(line: &Line) -> NoteLine {
    let (style, text) = match line {
        Line::Version(tag) => (NoteStyle::Version, tag.as_str()),
        Line::Section(title) => (NoteStyle::Section, *title),
        Line::Item(text) => (NoteStyle::Item, text.as_str()),
        Line::Empty => (NoteStyle::Empty, "변경 내용이 없습니다"),
    };
    NoteLine {
        style,
        text: text.into(),
    }
}

fn slint_row(row: &Row) -> RepositoryRow {
    RepositoryRow {
        id: row.id.to_string().into(),
        name: row.name.as_str().into(),
        full_name: row.full_name.as_str().into(),
        badge: row.badge.as_str().into(),
        status: match row.status {
            RepositoryStatus::Current => Status::Current,
            RepositoryStatus::UpdateAvailable => Status::Update,
            RepositoryStatus::Checking => Status::Checking,
            RepositoryStatus::Failed => Status::Failed,
            RepositoryStatus::NoReleases => Status::NoReleases,
        },
        status_text: row.status_text.as_str().into(),
        last_checked: row.last_checked.as_str().into(),
        can_open: row.can_open,
        installed: row.installed.as_str().into(),
    }
}

fn connect(window: &MainWindow) {
    fn with_id(event: fn(Uuid) -> Event) -> impl Fn(SharedString) {
        move |id| {
            if let Ok(id) = Uuid::from_str(&id) {
                send(event(id));
            }
        }
    }
    let app = window.global::<App>();
    app.on_add(|address| send(Event::Add(address.into())));
    app.on_check_all(|| send(Event::CheckAll));
    app.on_check_one(with_id(Event::CheckOne));
    app.on_open_release(with_id(Event::OpenRelease));
    app.on_open_notes(with_id(Event::OpenNotes));
    app.on_link_program(with_id(Event::AskProgram));
    app.on_choose(|index| send(Event::Choose(index as usize)));
    app.on_delete(with_id(Event::AskDelete));
    app.on_open_settings(|| send(Event::OpenSettings));
    app.on_cancel_settings(|| send(Event::CancelSettings));
    app.on_theme_selected(|index| {
        if let Some((mode, _)) = THEMES.get(index as usize) {
            send(Event::PreviewTheme(*mode));
        }
    });
    app.on_test_notification(|| send(Event::TestNotification));
    app.on_answer(|yes| send(Event::Answer(yes)));
    app.on_close_window(|| send(Event::CloseWindow));
    app.on_address_edited(|| send(Event::AddressEdited));
    let weak = window.as_weak();
    app.on_system_menu(move || {
        // Later, because the menu handles messages until it closes.
        let weak = weak.clone();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(main) = weak.upgrade() {
                window::show_system_menu(main.window());
            }
        });
    });
    app.on_save_settings(|| {
        let _ = slint::invoke_from_event_loop(|| {
            let event = CONTROLLER.with_borrow(|slot| {
                slot.as_ref()
                    .map(|controller| controller.host.edited_settings())
            });
            if let Some((settings, token)) = event {
                send(Event::SaveSettings { settings, token });
            }
        });
    });
    // Alt+F4 and the taskbar's close command.
    window.window().on_close_requested(|| {
        send(Event::CloseWindow);
        slint::CloseRequestResponse::KeepWindowShown
    });
}

impl Desktop {
    fn edited_settings(&self) -> (Settings, String) {
        let app = self.window.global::<App>();
        let settings = Settings {
            run_at_startup: app.get_run_at_startup(),
            minimize_to_tray_on_close: app.get_minimize_to_tray(),
            check_interval_minutes: CHECK_INTERVALS
                .get(app.get_interval_index() as usize)
                .copied()
                .unwrap_or_default(),
            include_prereleases: app.get_include_prereleases(),
            theme_mode: THEMES
                .get(app.get_theme_index() as usize)
                .map(|(mode, _)| *mode)
                .unwrap_or_default(),
            release_browser_id: self
                .browsers
                .get(app.get_browser_index() as usize)
                .map_or(watcher_core::model::SYSTEM_BROWSER, |item| item.id)
                .to_owned(),
        };
        (settings, app.get_token().into())
    }
}

fn place(main: &MainWindow) {
    let (width, height) = WINDOW_SIZE;
    main.window()
        .set_size(slint::LogicalSize::new(width, height));
    if let Some(position) = window::centered(width, height) {
        main.window().set_position(position);
    }
}

fn on_shell_event(event: ShellEvent) {
    match event {
        ShellEvent::Open => send(Event::ShowWindow),
        ShellEvent::Check => send(Event::CheckAll),
        ShellEvent::Exit => send(Event::Exit),
        ShellEvent::SessionChanged => send(Event::DesktopMayHaveChanged),
        ShellEvent::BalloonClicked | ShellEvent::SettingsChanged => {
            let _ = slint::invoke_from_event_loop(move || {
                let url = CONTROLLER.with_borrow(|slot| {
                    let host = &slot.as_ref()?.host;
                    if event == ShellEvent::SettingsChanged {
                        host.follow_system_theme();
                        return None;
                    }
                    Some(host.balloon_url.borrow().clone())
                });
                if let Some(url) = url.filter(|url| !url.is_empty()) {
                    send(Event::NotificationClicked(url));
                }
            });
        }
    }
}

impl Host for Desktop {
    fn now(&self) -> DateTime<FixedOffset> {
        Local::now().fixed_offset()
    }

    fn info(&self, message: &str) {
        self.logger.info(message);
    }

    fn error(&self, message: &str) {
        self.logger.error(message);
    }

    fn fetch(&self, fetch: Fetch) {
        std::thread::spawn(move || {
            let answer = github::latest_release(
                &WinHttp,
                &fetch.repository,
                fetch.include_prereleases,
                Some(&fetch.token),
            );
            send(Event::Fetched {
                fetch: Box::new(fetch),
                answer,
            });
        });
    }

    fn fetch_notes(&self, fetch: Fetch) {
        std::thread::spawn(move || {
            let result = github::release_notes(
                &WinHttp,
                &fetch.repository,
                fetch.include_prereleases,
                Some(&fetch.token),
            );
            send(Event::NotesFetched {
                repository: fetch.repository.id,
                result,
            });
        });
    }

    fn programs(&self) -> Vec<Program> {
        programs::installed()
    }

    fn check_update(&self, token: &str) {
        let token = token.to_owned();
        std::thread::spawn(move || {
            let result = self_update::check(&WinHttp, env!("CARGO_PKG_VERSION"), Some(&token));
            send(Event::UpdateChecked(result));
        });
    }

    fn download_update(&self, update: &Update) {
        let update = update.clone();
        let folder = self.identity.data.join("updates");
        std::thread::spawn(move || {
            let result = self_update::download(&WinHttp, &update, &folder);
            send(Event::UpdateDownloaded(result));
        });
    }

    fn start_installer(&self, path: &Path) -> bool {
        browser::start_installer(path)
    }

    fn save_settings(&self, settings: &Settings) -> io::Result<()> {
        store::save(&self.settings_file(), settings)
    }

    fn save_repositories(&self, repositories: &[Repository]) -> io::Result<()> {
        store::save(&self.repositories_file(), repositories)
    }

    fn save_token(&self, token: &str) -> io::Result<()> {
        credential::save(&self.identity.credential(), token)
    }

    fn set_startup(&self, enabled: bool) -> io::Result<()> {
        startup::set(&self.identity, enabled)
    }

    fn schedule(&self, minutes: u32) {
        let interval = Duration::from_secs(u64::from(minutes) * 60);
        self.schedule
            .start(TimerMode::Repeated, interval, || send(Event::CheckAll));
    }

    fn desktop_available(&self) -> bool {
        shell::desktop_available()
    }

    fn watch_desktop(&self, watch: bool) {
        if watch {
            self.desktop_poll
                .start(TimerMode::Repeated, DESKTOP_POLL, || {
                    send(Event::DesktopMayHaveChanged);
                });
        } else {
            self.desktop_poll.stop();
        }
    }

    fn notify(&self, notice: &Notice) -> Delivery {
        let pending = &notice.pending;
        let previous = pending.previous.as_deref().unwrap_or("새 Release");
        let delivery = self.deliver(&Toast {
            title: &format!("{} 업데이트", notice.name),
            text: &format!("{previous} → {}", pending.latest),
            url: Some(&pending.url),
        });
        self.logger.info(&format!(
            "알림 전달 {}: {} {}",
            match delivery {
                Delivery::Delivered => "완료",
                Delivery::Disabled => "불가(Windows 설정에서 꺼짐)",
                Delivery::Failed => "실패",
            },
            notice.name,
            pending.latest
        ));
        delivery
    }

    fn notify_test(&self) -> Delivery {
        self.deliver(&Toast {
            title: "GitHub Release Watcher",
            text: "테스트 알림이 정상적으로 전달되었습니다.",
            url: None,
        })
    }

    fn open_browser(&self, url: &str, browser_id: &str) -> bool {
        let opened = browser::open(url, browser_id);
        if !opened {
            self.logger.error("브라우저를 열지 못했습니다");
        }
        opened
    }

    fn apply_theme(&self, mode: ThemeMode) {
        self.theme.set(mode);
        self.follow_system_theme();
    }

    fn fill_settings(&self, settings: &Settings, token: &str) {
        let index = |found: Option<usize>| found.unwrap_or(0) as i32;
        let app = self.window.global::<App>();
        app.set_run_at_startup(settings.run_at_startup);
        app.set_minimize_to_tray(settings.minimize_to_tray_on_close);
        app.set_include_prereleases(settings.include_prereleases);
        app.set_theme_index(index(
            THEMES
                .iter()
                .position(|(mode, _)| *mode == settings.theme_mode),
        ));
        app.set_interval_index(index(
            CHECK_INTERVALS
                .iter()
                .position(|minutes| *minutes == settings.check_interval_minutes),
        ));
        app.set_browser_index(index(
            self.browsers
                .iter()
                .position(|item| item.id == settings.release_browser_id),
        ));
        app.set_token(token.into());
    }

    fn clear_address(&self) {
        self.window.global::<App>().set_address("".into());
    }

    fn show_window(&self) {
        // Later, because showing a window handles messages that may send events.
        let weak = self.window.as_weak();
        let first = self.placed.set(()).is_ok();
        Timer::single_shot(Duration::ZERO, move || {
            let Some(main) = weak.upgrade() else {
                return;
            };
            if first {
                place(&main);
            }
            if main.show().is_err() {
                return;
            }
            window::round_corners(main.window());
            window::bring_to_front(main.window());
            if first {
                main.invoke_focus_address();
                // The first layout pass shrinks the window to its minimum width.
                Timer::single_shot(Duration::from_millis(1), move || {
                    if let Some(main) = weak.upgrade() {
                        place(&main);
                    }
                });
            }
        });
    }

    fn hide_window(&self) {
        let weak = self.window.as_weak();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(main) = weak.upgrade() {
                let _ = main.hide();
            }
        });
    }

    fn quit(&self) {
        let _ = slint::quit_event_loop();
    }
}

/// Runs until the user or Windows ends the program.
pub fn run(host: Desktop, background: bool, test_notification: bool) -> Result<(), String> {
    let settings = store::load(&host.settings_file());
    let repositories = store::load(&host.repositories_file());
    let token = credential::read(&host.identity.credential()).unwrap_or_else(|error| {
        host.error(&format!("GitHub Token 로드 실패 | {error}"));
        None
    });
    let browsers = host.browsers.clone();
    let logger = host.logger.clone();
    let mut controller = Controller::new(
        host,
        settings,
        repositories,
        token.unwrap_or_default(),
        |id| watcher_core::browsers::normalize(id, &browsers).to_owned(),
    );
    controller.start();
    controller.host.render(controller.view());
    CONTROLLER.set(Some(controller));
    if !background {
        send(Event::ShowWindow);
    }
    if test_notification {
        send(Event::TestNotification);
    }
    let result = slint::run_event_loop_until_quit().map_err(|error| error.to_string());
    // Removes the tray icon.
    drop(CONTROLLER.take());
    logger.info("앱 종료");
    result
}

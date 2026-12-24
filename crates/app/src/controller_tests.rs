use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, FixedOffset, Local};
use watcher_core::github::{Answer, Release};
use watcher_core::installed::Program;
use watcher_core::model::{Repository, RepositoryStatus, Settings, ThemeMode};
use watcher_core::notes::{Line, Note};
use watcher_core::self_update::Update;
use watcher_core::store::Loaded;

use crate::controller::{Controller, Delivery, Event, Fetch, Host, Notice};

/// Records what the controller asked for.
struct Fake {
    fetches: RefCell<Vec<Fetch>>,
    calls: RefCell<Vec<String>>,
    notices: RefCell<Vec<Notice>>,
    saved: RefCell<Vec<Repository>>,
    delivery: Cell<Delivery>,
    unlocked: Cell<bool>,
    can_save: Cell<bool>,
    programs: RefCell<Vec<Program>>,
}

impl Fake {
    fn call(&self, text: impl Into<String>) {
        self.calls.borrow_mut().push(text.into());
    }

    fn saving(&self) -> io::Result<()> {
        if self.can_save.get() {
            Ok(())
        } else {
            Err(io::Error::other("disk full"))
        }
    }
}

impl Host for Fake {
    fn now(&self) -> DateTime<FixedOffset> {
        Local::now().fixed_offset()
    }
    fn info(&self, _: &str) {}
    fn error(&self, message: &str) {
        self.call(format!("error {message}"));
    }
    fn fetch(&self, fetch: Fetch) {
        self.fetches.borrow_mut().push(fetch);
    }
    fn fetch_notes(&self, fetch: Fetch) {
        self.call(format!("notes {}", fetch.repository.repository));
    }
    fn programs(&self) -> Vec<Program> {
        self.programs.borrow().clone()
    }
    fn check_update(&self, _: &str) {
        self.call("check update");
    }
    fn download_update(&self, update: &Update) {
        self.call(format!("download {}", update.version));
    }
    fn start_installer(&self, path: &Path) -> bool {
        self.call(format!("install {}", path.display()));
        true
    }
    fn save_settings(&self, settings: &Settings) -> io::Result<()> {
        self.saving()?;
        self.call(format!("save settings {}", settings.check_interval_minutes));
        Ok(())
    }
    fn save_repositories(&self, repositories: &[Repository]) -> io::Result<()> {
        self.saving()?;
        self.saved.replace(repositories.to_vec());
        self.call("save repositories");
        Ok(())
    }
    fn save_token(&self, token: &str) -> io::Result<()> {
        self.call(format!("token {token}"));
        Ok(())
    }
    fn set_startup(&self, enabled: bool) -> io::Result<()> {
        self.call(format!("startup {enabled}"));
        Ok(())
    }
    fn schedule(&self, minutes: u32) {
        self.call(format!("schedule {minutes}"));
    }
    fn desktop_available(&self) -> bool {
        self.unlocked.get()
    }
    fn watch_desktop(&self, watch: bool) {
        self.call(format!("watch {watch}"));
    }
    fn notify(&self, notice: &Notice) -> Delivery {
        self.notices.borrow_mut().push(notice.clone());
        self.delivery.get()
    }
    fn notify_test(&self) -> Delivery {
        self.delivery.get()
    }
    fn open_browser(&self, url: &str, browser_id: &str) -> bool {
        self.call(format!("open {browser_id} {url}"));
        true
    }
    fn apply_theme(&self, mode: ThemeMode) {
        self.call(format!("theme {mode:?}"));
    }
    fn fill_settings(&self, settings: &Settings, token: &str) {
        self.call(format!("fill {:?} {token}", settings.theme_mode));
    }
    fn clear_address(&self) {
        self.call("clear address");
    }
    fn show_window(&self) {
        self.call("show");
    }
    fn hide_window(&self) {
        self.call("hide");
    }
    fn quit(&self) {
        self.call("quit");
    }
}

fn url(version: &str) -> String {
    format!("https://github.com/o/r/releases/tag/{version}")
}

fn release(version: &str) -> Answer {
    Answer::Release {
        release: Release {
            tag: version.to_owned(),
            url: url(version),
        },
        etag: Some(format!("\"{version}\"")),
    }
}

fn watched(name: &str) -> Repository {
    let mut repository = Repository::new("o", name, &format!("https://github.com/o/{name}"));
    repository.last_known_version = Some("v1".to_owned());
    repository.latest_version = Some("v1".to_owned());
    repository.last_notified_version = Some("v1".to_owned());
    repository.latest_release_url = Some(url("v1"));
    repository.e_tag = Some("\"v1\"".to_owned());
    repository.status = RepositoryStatus::Current;
    repository
}

fn controller_with(
    settings: io::Result<Loaded<Settings>>,
    repositories: io::Result<Loaded<Vec<Repository>>>,
) -> Controller<Fake> {
    let host = Fake {
        fetches: RefCell::default(),
        calls: RefCell::default(),
        notices: RefCell::default(),
        saved: RefCell::default(),
        delivery: Cell::new(Delivery::Delivered),
        unlocked: Cell::new(true),
        can_save: Cell::new(true),
        programs: RefCell::default(),
    };
    Controller::new(host, settings, repositories, "secret".to_owned(), |id| {
        id.to_owned()
    })
}

fn controller(names: &[&str]) -> Controller<Fake> {
    let repositories = names.iter().map(|name| watched(name)).collect();
    controller_with(Ok(Loaded::Missing), Ok(Loaded::Value(repositories)))
}

/// Answers the oldest open request.
fn answer(controller: &mut Controller<Fake>, answer: Answer) {
    let fetch = Box::new(controller.host.fetches.borrow_mut().remove(0));
    controller.handle(Event::Fetched { fetch, answer });
}

fn took(controller: &Controller<Fake>, call: &str) -> bool {
    let calls = controller.host.calls.take();
    calls.iter().any(|made| made.starts_with(call))
}

fn update() -> Update {
    Update {
        version: "2.0.1".to_owned(),
        installer_name: "setup.exe".to_owned(),
        installer_url: String::new(),
        checksum_url: String::new(),
        notes: "- feat: search".to_owned(),
    }
}

#[test]
fn starting_checks_every_repository_in_turn_and_reports_news_once() {
    let mut controller = controller(&["a", "b"]);
    controller.start();
    assert_eq!(controller.host.fetches.borrow().len(), 1);
    assert_eq!(controller.host.fetches.borrow()[0].token, "secret");
    assert!(controller.view().checking);
    controller.handle(Event::CheckAll);
    assert_eq!(controller.host.fetches.borrow().len(), 1, "no second run");

    answer(&mut controller, release("v2"));
    answer(&mut controller, Answer::NotModified);
    let view = controller.view();
    assert!(!view.checking);
    assert_eq!(view.summary, "업데이트 1개");
    assert_eq!(view.last_check, "마지막 전체 확인: 방금 전");
    assert_eq!(controller.host.notices.borrow().len(), 1);
    assert_eq!(
        controller.host.saved.borrow()[0]
            .last_notified_version
            .as_deref(),
        Some("v2")
    );

    controller.handle(Event::CheckAll);
    answer(&mut controller, release("v2"));
    answer(&mut controller, Answer::NotModified);
    assert_eq!(controller.host.notices.borrow().len(), 1);
}

#[test]
fn an_undelivered_notification_is_tried_again_at_the_next_check() {
    let mut controller = controller(&["a"]);
    controller.host.delivery.set(Delivery::Disabled);
    controller.start();
    answer(&mut controller, release("v2"));
    controller.host.delivery.set(Delivery::Delivered);
    controller.handle(Event::CheckAll);
    answer(&mut controller, Answer::NotModified);
    assert_eq!(controller.host.notices.borrow().len(), 2);
}

#[test]
fn a_locked_desktop_holds_one_notification_per_repository() {
    let mut controller = controller(&["a", "b"]);
    controller.host.unlocked.set(false);
    controller.start();
    answer(&mut controller, release("v2"));
    answer(&mut controller, release("v2"));
    controller.handle(Event::CheckAll);
    answer(&mut controller, release("v3"));
    answer(&mut controller, Answer::NotModified);
    controller.handle(Event::DesktopMayHaveChanged);
    assert!(controller.host.notices.borrow().is_empty());

    // The second one was opened by hand before the desktop came back.
    let second = controller.view().rows[1].id;
    controller.handle(Event::OpenRelease(second));
    controller.host.unlocked.set(true);
    controller.handle(Event::DesktopMayHaveChanged);
    controller.handle(Event::DesktopMayHaveChanged);
    let notices = controller.host.notices.borrow();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].pending.latest, "v3");
    drop(notices);
    assert!(took(&controller, "watch false"));
}

#[test]
fn adding_validates_rejects_duplicates_and_keeps_the_text_on_failure() {
    let mut controller = controller(&["a"]);
    controller.handle(Event::Add("https://example.com/o/r".to_owned()));
    assert!(controller.view().input_error.contains("github.com"));
    controller.handle(Event::Add("https://github.com/O/A".to_owned()));
    assert_eq!(controller.view().input_error, "이미 등록된 저장소입니다");
    assert!(controller.host.fetches.borrow().is_empty());

    controller.handle(Event::Add("https://github.com/o/new/releases".to_owned()));
    answer(&mut controller, Answer::NotFound);
    assert_eq!(controller.view().input_error, "저장소를 찾을 수 없습니다");
    assert!(!took(&controller, "clear address"));

    controller.handle(Event::Add("https://github.com/o/new".to_owned()));
    answer(&mut controller, release("v5"));
    let view = controller.view();
    assert_eq!((view.rows.len(), view.rows[0].name.as_str()), (2, "new"));
    assert_eq!(view.input_error, "");
    assert!(took(&controller, "clear address"));
    assert!(controller.host.notices.borrow().is_empty());
}

#[test]
fn opening_a_release_uses_the_chosen_browser_and_clears_the_update() {
    let mut controller = controller(&["a"]);
    controller.start();
    answer(&mut controller, release("v2"));
    controller.handle(Event::NotificationClicked(url("v2")));
    assert_eq!(controller.view().summary, "모든 저장소가 최신입니다");
    assert!(took(&controller, &format!("open system {}", url("v2"))));
    assert_eq!(
        controller.host.saved.borrow()[0]
            .last_known_version
            .as_deref(),
        Some("v2")
    );
}

#[test]
fn deleting_asks_first_and_survives_a_running_check() {
    let mut controller = controller(&["a", "b"]);
    controller.start();
    let first = controller.view().rows[0].id;
    controller.handle(Event::AskDelete(first));
    controller.handle(Event::Answer(false));
    assert_eq!(controller.view().rows.len(), 2);
    controller.handle(Event::AskDelete(first));
    controller.handle(Event::Answer(true));
    assert_eq!(controller.view().rows.len(), 1);
    answer(&mut controller, release("v2"));
    answer(&mut controller, Answer::NotModified);
    assert!(!controller.view().checking);
    assert!(controller.host.notices.borrow().is_empty());
    assert_eq!(controller.host.saved.borrow().len(), 1);
}

#[test]
fn changing_the_prerelease_filter_forces_a_full_answer() {
    let mut controller = controller(&["a"]);
    controller.start();
    let settings = Settings {
        include_prereleases: true,
        check_interval_minutes: 60,
        ..Settings::default()
    };
    controller.handle(Event::OpenSettings);
    controller.handle(Event::SaveSettings {
        settings,
        token: " new ".to_owned(),
    });
    assert!(!controller.view().settings_open);
    assert_eq!(controller.host.saved.borrow()[0].e_tag, None);
    // The answer to a request made with the old filter must not bring its tag back.
    answer(&mut controller, release("v1"));
    assert_eq!(controller.host.saved.borrow()[0].e_tag, None);

    controller.handle(Event::CheckAll);
    let fetches = controller.host.fetches.borrow();
    assert!(fetches[0].include_prereleases);
    assert_eq!(fetches[0].token, "new");
    drop(fetches);
    let calls = controller.host.calls.take();
    assert!(calls.contains(&"schedule 60".to_owned()) && calls.contains(&"token new".to_owned()));
}

#[test]
fn cancelling_settings_restores_the_theme_and_saves_nothing() {
    let mut controller = controller(&[]);
    controller.handle(Event::OpenSettings);
    controller.handle(Event::PreviewTheme(ThemeMode::Light));
    controller.handle(Event::CancelSettings);
    let calls = controller.host.calls.take();
    assert_eq!(calls, ["fill System secret", "theme Light", "theme System"]);
}

#[test]
fn a_failed_save_is_shown_and_keeps_the_settings_open() {
    let mut controller = controller(&["a"]);
    controller.host.can_save.set(false);
    controller.handle(Event::OpenSettings);
    controller.handle(Event::SaveSettings {
        settings: Settings::default(),
        token: String::new(),
    });
    let view = controller.view();
    assert!(view.settings_open);
    assert_eq!(view.banner, "설정을 저장하지 못했습니다");
    controller.start();
    answer(&mut controller, Answer::NotModified);
    assert_eq!(
        controller.view().banner,
        "저장소 목록을 저장하지 못했습니다"
    );
}

#[test]
fn an_unreadable_file_is_reported_and_never_replaced() {
    let mut controller = controller_with(
        Err(io::Error::other("in use")),
        Err(io::Error::other("in use")),
    );
    controller.start();
    assert!(!took(&controller, "startup"));
    assert!(controller.view().dialog.is_some());
    controller.handle(Event::Add("https://github.com/o/r".to_owned()));
    answer(&mut controller, release("v1"));
    controller.handle(Event::SaveSettings {
        settings: Settings::default(),
        token: String::new(),
    });
    assert!(!took(&controller, "save"));

    let mut controller = controller_with(
        Ok(Loaded::Broken(PathBuf::from("settings.json.broken-1"))),
        Ok(Loaded::Missing),
    );
    controller.start();
    let calls = controller.host.calls.take();
    assert!(calls.contains(&"show".to_owned()), "also on a tray start");
    assert!(!calls.iter().any(|call| call.starts_with("startup")));
    let dialog = controller.view().dialog.unwrap();
    assert!(dialog.message.contains("settings.json.broken-1"));
}

#[test]
fn autostart_is_left_alone_until_there_are_stored_settings() {
    let mut controller = controller(&[]);
    controller.start();
    let calls = controller.host.calls.take();
    assert!(!calls.iter().any(|call| call.starts_with("startup")));
    assert!(!calls.contains(&"show".to_owned()));

    let settings = Settings {
        run_at_startup: true,
        ..Settings::default()
    };
    let mut controller = controller_with(Ok(Loaded::Value(settings)), Ok(Loaded::Missing));
    controller.start();
    assert!(took(&controller, "startup true"));
}

#[test]
fn an_input_error_stays_away_once_the_address_was_edited() {
    let mut controller = controller(&["a"]);
    controller.handle(Event::Add("nonsense".to_owned()));
    assert!(!controller.view().input_error.is_empty());
    controller.handle(Event::AddressEdited);
    controller.handle(Event::OpenSettings);
    assert!(controller.view().input_error.is_empty());
}

#[test]
fn updating_waits_for_the_desktop_asks_and_quits_after_the_installer_started() {
    let mut controller = controller(&[]);
    controller.host.unlocked.set(false);
    controller.handle(Event::UpdateChecked(Ok(Some(update()))));
    assert!(controller.view().dialog.is_none());
    controller.host.unlocked.set(true);
    controller.handle(Event::DesktopMayHaveChanged);
    assert!(controller.view().dialog.unwrap().message.contains("2.0.1"));
    assert!(took(&controller, "show"));
    controller.handle(Event::Answer(true));
    assert!(took(&controller, "download 2.0.1"));
    controller.handle(Event::UpdateDownloaded(Err("실패")));
    assert!(took(&controller, "show"));
    assert_eq!(controller.view().dialog.unwrap().message, "실패");
    controller.handle(Event::Answer(true));
    assert!(!took(&controller, "quit"));
    controller.handle(Event::UpdateDownloaded(Ok("setup.exe".into())));
    let calls = controller.host.calls.take();
    assert_eq!(calls, ["install setup.exe", "quit"]);
}

#[test]
fn release_notes_load_into_the_open_dialog_and_can_open_the_release() {
    let mut controller = controller(&["a"]);
    let id = controller.view().rows[0].id;
    let found = || {
        Ok(vec![Note {
            tag: "v2".to_owned(),
            body: "- fix: crash".to_owned(),
        }])
    };
    controller.handle(Event::OpenNotes(id));
    assert!(took(&controller, "notes a"));
    assert!(controller.view().dialog.unwrap().notes.is_empty());
    controller.handle(Event::NotesFetched {
        repository: id,
        result: found(),
    });
    let dialog = controller.view().dialog.unwrap();
    assert!(dialog.notes.contains(&Line::Item("fix: crash".to_owned())));
    controller.handle(Event::Answer(true));
    assert!(took(&controller, &format!("open system {}", url("v1"))));

    // An answer that arrives after closing shows nothing.
    controller.handle(Event::OpenNotes(id));
    controller.handle(Event::Answer(false));
    controller.handle(Event::NotesFetched {
        repository: id,
        result: found(),
    });
    assert!(controller.view().dialog.is_none());
}

#[test]
fn a_linked_program_decides_whether_there_is_an_update() {
    let program = |version: &str| Program {
        name: format!("Some App {version}"),
        version: version.to_owned(),
        urls: Vec::new(),
    };
    let mut controller = controller(&["a"]);
    controller.host.programs.replace(vec![program("0.9")]);
    controller.start();
    answer(&mut controller, Answer::NotModified);
    let id = controller.view().rows[0].id;
    assert_eq!(controller.view().rows[0].installed, "", "another name");

    controller.handle(Event::AskProgram(id));
    let dialog = controller.view().dialog.unwrap();
    assert_eq!(dialog.choices[2..], ["Some App"]);
    controller.handle(Event::Choose(2));
    let view = controller.view();
    assert!(view.dialog.is_none());
    assert_eq!(view.rows[0].installed, "Some App 0.9");
    assert_eq!(view.rows[0].badge, "0.9 → v1");
    assert_eq!(view.summary, "업데이트 1개");
    let saved = controller.host.saved.borrow()[0].installed_app.clone();
    assert_eq!(saved.as_deref(), Some("Some App"));

    // Updated while the window was closed.
    controller.host.programs.replace(vec![program("1.0")]);
    controller.handle(Event::ShowWindow);
    assert_eq!(controller.view().summary, "모든 저장소가 최신입니다");

    controller.handle(Event::AskProgram(id));
    controller.handle(Event::Choose(1));
    assert_eq!(controller.view().rows[0].installed, "");
}

#[test]
fn closing_hides_or_quits_as_configured() {
    let mut controller = controller(&[]);
    controller.handle(Event::CloseWindow);
    assert!(took(&controller, "hide"));
    controller.handle(Event::SaveSettings {
        settings: Settings {
            minimize_to_tray_on_close: false,
            ..Settings::default()
        },
        token: String::new(),
    });
    controller.handle(Event::CloseWindow);
    assert!(took(&controller, "quit"));
}

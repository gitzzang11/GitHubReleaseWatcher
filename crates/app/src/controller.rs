//! What the program does in response to the user, GitHub and Windows. It runs on the UI thread and
//! reaches the outside only through `Host`, so slow work never blocks the window.

use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;

use chrono::{DateTime, FixedOffset};
use uuid::Uuid;
use watcher_core::github::Answer;
use watcher_core::installed::{self, Program};
use watcher_core::model::{Repository, RepositoryStatus, Settings, ThemeMode};
use watcher_core::notes::{self, Line, Note};
use watcher_core::releases::{self, Pending};
use watcher_core::self_update::Update;
use watcher_core::store::Loaded;
use watcher_core::text::relative_time;
use watcher_core::{address, same};

/// The choices above the programs in the list a repository is linked from.
const FIND_PROGRAM: &str = "자동으로 찾기";
const NO_PROGRAM: &str = "연결 안 함";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub repository: Uuid,
    pub name: String,
    pub pending: Pending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Delivered,
    Disabled,
    Failed,
}

/// One request to GitHub, answered later by `Event::Fetched`.
#[derive(Clone, Debug)]
pub struct Fetch {
    pub repository: Repository,
    pub include_prereleases: bool,
    pub token: String,
}

#[derive(Debug)]
pub enum Event {
    Add(String),
    AddressEdited,
    CheckAll,
    CheckOne(Uuid),
    OpenRelease(Uuid),
    OpenNotes(Uuid),
    AskProgram(Uuid),
    /// A row of the open dialog's choices.
    Choose(usize),
    NotesFetched {
        repository: Uuid,
        result: Result<Vec<Note>, &'static str>,
    },
    AskDelete(Uuid),
    OpenSettings,
    CancelSettings,
    PreviewTheme(ThemeMode),
    SaveSettings {
        settings: Settings,
        token: String,
    },
    TestNotification,
    Answer(bool),
    CloseWindow,
    ShowWindow,
    NotificationClicked(String),
    Fetched {
        fetch: Box<Fetch>,
        answer: Answer,
    },
    UpdateChecked(Result<Option<Update>, &'static str>),
    UpdateDownloaded(Result<PathBuf, &'static str>),
    /// The session was locked or unlocked, or it is time to look again.
    DesktopMayHaveChanged,
    Exit,
}

pub trait Host {
    fn now(&self) -> DateTime<FixedOffset>;
    fn info(&self, message: &str);
    fn error(&self, message: &str);
    fn fetch(&self, fetch: Fetch);
    /// Answered by `Event::NotesFetched`.
    fn fetch_notes(&self, fetch: Fetch);
    fn programs(&self) -> Vec<Program>;
    fn check_update(&self, token: &str);
    fn download_update(&self, update: &Update);
    fn start_installer(&self, path: &std::path::Path) -> bool;
    fn save_settings(&self, settings: &Settings) -> io::Result<()>;
    fn save_repositories(&self, repositories: &[Repository]) -> io::Result<()>;
    fn save_token(&self, token: &str) -> io::Result<()>;
    fn set_startup(&self, enabled: bool) -> io::Result<()>;
    /// Checks run on this interval from now on.
    fn schedule(&self, minutes: u32);
    fn desktop_available(&self) -> bool;
    /// While set, `DesktopMayHaveChanged` arrives every few seconds.
    fn watch_desktop(&self, watch: bool);
    fn notify(&self, notice: &Notice) -> Delivery;
    fn notify_test(&self) -> Delivery;
    fn open_browser(&self, url: &str, browser_id: &str) -> bool;
    fn apply_theme(&self, mode: ThemeMode);
    fn fill_settings(&self, settings: &Settings, token: &str);
    fn clear_address(&self);
    fn show_window(&self);
    fn hide_window(&self);
    fn quit(&self);
}

pub struct Row {
    pub id: Uuid,
    pub name: String,
    pub full_name: String,
    pub badge: String,
    pub status: RepositoryStatus,
    pub status_text: String,
    pub last_checked: String,
    pub can_open: bool,
    /// Name and version of the installed program it is compared with, or empty.
    pub installed: String,
}

#[derive(Default)]
pub struct View {
    pub rows: Vec<Row>,
    pub summary: String,
    pub last_check: String,
    pub checking: bool,
    pub input_error: String,
    pub banner: String,
    pub settings_open: bool,
    pub dialog: Option<Dialog>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub title: String,
    pub message: String,
    /// A yes-or-no question instead of a plain message.
    pub question: bool,
    pub yes: &'static str,
    pub no: &'static str,
    /// Release notes listed below the message.
    pub notes: Vec<Line>,
    /// Rows the user picks one of.
    pub choices: Vec<String>,
    about: About,
}

impl Dialog {
    fn message(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            question: false,
            yes: "확인",
            no: "",
            notes: Vec::new(),
            choices: Vec::new(),
            about: About::Nothing,
        }
    }

    fn question(title: impl Into<String>, message: impl Into<String>, about: About) -> Self {
        Self {
            question: true,
            yes: "예",
            no: "아니요",
            about,
            ..Self::message(title, message)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum About {
    Nothing,
    Delete(Uuid),
    Update(Update),
    Notes(Uuid),
    /// The titles offered after the two fixed choices.
    Program(Uuid, Vec<String>),
}

enum Job {
    All { left: VecDeque<Uuid> },
    One,
    Add,
}

pub struct Controller<H: Host> {
    pub host: H,
    settings: Settings,
    repositories: Vec<Repository>,
    token: String,
    /// The settings are the user's own, not the defaults that replace a missing or broken file.
    settings_loaded: bool,
    /// Off when an unreadable file must not be replaced.
    may_save_settings: bool,
    may_save_repositories: bool,
    job: Option<Job>,
    last_full_check: Option<DateTime<FixedOffset>>,
    input_error: String,
    banner: String,
    settings_open: bool,
    dialogs: VecDeque<Dialog>,
    deferred: Vec<Notice>,
    waiting_update: Option<Update>,
    programs: Vec<Program>,
}

impl<H: Host> Controller<H> {
    pub fn new(
        host: H,
        settings: io::Result<Loaded<Settings>>,
        repositories: io::Result<Loaded<Vec<Repository>>>,
        token: String,
        known_browser: impl Fn(&str) -> String,
    ) -> Self {
        let mut dialogs = VecDeque::new();
        let mut may_save = [true; 2];
        let settings_loaded = matches!(settings, Ok(Loaded::Value(_)));
        let mut settings = match settings {
            Ok(Loaded::Value(settings)) => settings,
            Ok(Loaded::Missing) => Settings::default(),
            problem => {
                may_save[0] = report(&host, &mut dialogs, "설정", problem);
                Settings::default()
            }
        };
        settings.normalize();
        settings.release_browser_id = known_browser(&settings.release_browser_id);
        let repositories = match repositories {
            Ok(Loaded::Value(repositories)) => repositories,
            Ok(Loaded::Missing) => Vec::new(),
            problem => {
                may_save[1] = report(&host, &mut dialogs, "저장소 목록", problem);
                Vec::new()
            }
        };
        let [may_save_settings, may_save_repositories] = may_save;
        Self {
            host,
            settings,
            repositories,
            token,
            settings_loaded,
            may_save_settings,
            may_save_repositories,
            job: None,
            last_full_check: None,
            input_error: String::new(),
            banner: String::new(),
            settings_open: false,
            dialogs,
            deferred: Vec::new(),
            waiting_update: None,
            programs: Vec::new(),
        }
    }

    pub fn start(&mut self) {
        self.host.apply_theme(self.settings.theme_mode);
        // Defaults must not undo the autostart the user chose before the file was lost.
        if self.settings_loaded
            && let Err(error) = self.host.set_startup(self.settings.run_at_startup)
        {
            self.host
                .error(&format!("Windows 시작 프로그램 동기화 실패 | {error}"));
        }
        self.host.schedule(self.settings.check_interval_minutes);
        self.host.check_update(&self.token);
        self.check_all();
        if !self.dialogs.is_empty() {
            // Data could not be read, so the user must hear about it even on a tray start.
            self.host.show_window();
        }
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Add(input) => self.add(&input),
            Event::AddressEdited => self.input_error.clear(),
            Event::CheckAll => self.check_all(),
            Event::CheckOne(id) => self.check_one(id),
            Event::OpenRelease(id) => self.open_release(id),
            Event::OpenNotes(id) => self.open_notes(id),
            Event::AskProgram(id) => self.ask_program(id),
            Event::Choose(index) => self.choose(index),
            Event::NotesFetched { repository, result } => self.notes_fetched(repository, result),
            Event::AskDelete(id) => self.ask_delete(id),
            Event::OpenSettings => {
                self.host.fill_settings(&self.settings, &self.token);
                self.settings_open = true;
            }
            Event::CancelSettings => {
                self.host.apply_theme(self.settings.theme_mode);
                self.settings_open = false;
            }
            Event::PreviewTheme(mode) => self.host.apply_theme(mode),
            Event::SaveSettings { settings, token } => self.save_settings(settings, token),
            Event::TestNotification => {
                self.banner = match self.host.notify_test() {
                    Delivery::Delivered => "Windows에 테스트 알림을 보냈습니다",
                    Delivery::Disabled => "Windows 설정에서 이 앱의 알림이 꺼져 있습니다",
                    Delivery::Failed => "테스트 알림을 보내지 못했습니다",
                }
                .to_owned();
            }
            Event::Answer(yes) => self.answer(yes),
            Event::CloseWindow => {
                if self.settings.minimize_to_tray_on_close {
                    self.host.hide_window();
                } else {
                    self.host.quit();
                }
            }
            Event::ShowWindow => {
                // The user may have updated something since the last check.
                self.refresh_installed();
                self.host.show_window();
            }
            Event::NotificationClicked(url) => self.open_from_notification(&url),
            Event::Fetched { fetch, answer } => self.fetched(*fetch, answer),
            Event::UpdateChecked(result) => self.update_checked(result),
            Event::UpdateDownloaded(result) => self.update_downloaded(result),
            Event::DesktopMayHaveChanged => self.desktop_may_have_changed(),
            Event::Exit => self.host.quit(),
        }
    }

    pub fn view(&self) -> View {
        let now = self.host.now();
        let updates = self
            .repositories
            .iter()
            .filter(|repository| repository.has_update())
            .count();
        View {
            rows: self
                .repositories
                .iter()
                .map(|repository| Row {
                    id: repository.id,
                    name: repository.repository.clone(),
                    full_name: repository.full_name(),
                    badge: repository.version_badge(),
                    status: repository.status,
                    status_text: repository.status_text(),
                    last_checked: match repository.last_checked_at {
                        Some(at) => format!("마지막 확인: {}", relative_time(now, at)),
                        None => "마지막 확인: 아직 확인하지 않음".to_owned(),
                    },
                    can_open: repository.latest_release_url.is_some(),
                    installed: repository
                        .installed
                        .as_ref()
                        .map_or_else(String::new, |program| {
                            format!("{} {}", installed::title(&program.name), program.version)
                        }),
                })
                .collect(),
            summary: match updates {
                0 => "모든 저장소가 최신입니다".to_owned(),
                count => format!("업데이트 {count}개"),
            },
            last_check: match self.last_full_check {
                Some(at) => format!("마지막 전체 확인: {}", relative_time(now, at)),
                None => "마지막 전체 확인: 아직 없음".to_owned(),
            },
            checking: self.job.is_some(),
            input_error: self.input_error.clone(),
            banner: self.banner.clone(),
            settings_open: self.settings_open,
            dialog: self.dialogs.front().cloned(),
        }
    }

    fn position(&self, id: Uuid) -> Option<usize> {
        self.repositories
            .iter()
            .position(|repository| repository.id == id)
    }

    fn save_repositories(&mut self) -> bool {
        let result = if self.may_save_repositories {
            self.host.save_repositories(&self.repositories)
        } else {
            Err(io::Error::other("읽지 못한 파일을 덮어쓰지 않음"))
        };
        if let Err(error) = &result {
            self.banner = "저장소 목록을 저장하지 못했습니다".to_owned();
            self.host.error(&format!("저장소 목록 저장 실패 | {error}"));
        }
        result.is_ok()
    }

    // Checking

    fn fetch(&self, repository: Repository) {
        self.host.fetch(self.request(repository));
    }

    fn request(&self, repository: Repository) -> Fetch {
        Fetch {
            repository,
            include_prereleases: self.settings.include_prereleases,
            token: self.token.clone(),
        }
    }

    fn check_all(&mut self) {
        if self.job.is_some() || self.repositories.is_empty() {
            return;
        }
        self.refresh_installed();
        self.banner.clear();
        let left = self.repositories.iter().map(|item| item.id).collect();
        self.job = Some(Job::All { left });
        self.check_next();
    }

    fn check_next(&mut self) {
        while let Some(Job::All { left }) = &mut self.job {
            match left.pop_front() {
                Some(id) => {
                    if self.start_check(id) {
                        return;
                    }
                }
                None => {
                    self.job = None;
                    self.last_full_check = Some(self.host.now());
                    if self.save_repositories() {
                        self.host.info(&format!(
                            "전체 Release 확인 완료: {}개 저장소",
                            self.repositories.len()
                        ));
                    }
                }
            }
        }
    }

    /// False when the repository was deleted meanwhile.
    fn start_check(&mut self, id: Uuid) -> bool {
        let Some(index) = self.position(id) else {
            return false;
        };
        let repository = &mut self.repositories[index];
        repository.status = RepositoryStatus::Checking;
        let repository = repository.clone();
        self.fetch(repository);
        true
    }

    fn check_one(&mut self, id: Uuid) {
        if self.job.is_some() {
            return;
        }
        self.refresh_installed();
        if self.start_check(id) {
            self.job = Some(Job::One);
        }
    }

    fn add(&mut self, input: &str) {
        if self.job.is_some() || input.trim().is_empty() {
            return;
        }
        let Some(address) = address::parse(input) else {
            self.input_error = "github.com의 저장소 또는 Release 링크를 입력해 주세요".to_owned();
            return;
        };
        if self.repositories.iter().any(|repository| {
            same(&repository.owner, &address.owner)
                && same(&repository.repository, &address.repository)
        }) {
            self.input_error = "이미 등록된 저장소입니다".to_owned();
            return;
        }
        self.input_error.clear();
        self.job = Some(Job::Add);
        self.fetch(Repository::new(
            &address.owner,
            &address.repository,
            &address.url,
        ));
    }

    fn fetched(&mut self, fetch: Fetch, answer: Answer) {
        let filter_changed = fetch.include_prereleases != self.settings.include_prereleases;
        match self.job {
            Some(Job::Add) => {
                self.job = None;
                self.added(fetch.repository, answer, filter_changed);
            }
            Some(Job::One) => {
                self.job = None;
                self.checked(fetch.repository.id, answer, filter_changed);
                self.save_repositories();
            }
            Some(Job::All { .. }) => {
                self.checked(fetch.repository.id, answer, filter_changed);
                self.check_next();
            }
            None => {}
        }
    }

    fn added(&mut self, mut repository: Repository, answer: Answer, filter_changed: bool) {
        match answer {
            Answer::NotFound => self.input_error = "저장소를 찾을 수 없습니다".to_owned(),
            Answer::Failed(message) => self.input_error = message.to_owned(),
            answer => {
                self.programs = self.host.programs();
                let program = installed::find(&repository, &self.programs).cloned();
                releases::set_installed(&mut repository, program);
                releases::apply(&mut repository, answer, self.host.now());
                // The first answer was chosen before the installed program was known.
                if filter_changed || repository.installed.is_some() {
                    repository.e_tag = None;
                }
                self.repositories.insert(0, repository);
                self.host.clear_address();
                self.save_repositories();
            }
        }
    }

    fn checked(&mut self, id: Uuid, answer: Answer, filter_changed: bool) {
        let Some(index) = self.position(id) else {
            return;
        };
        let now = self.host.now();
        let repository = &mut self.repositories[index];
        if let Answer::Failed(message) = &answer {
            self.host.error(&format!(
                "저장소 확인 실패: {} - {message}",
                repository.full_name()
            ));
        }
        let pending = releases::apply(repository, answer, now);
        if filter_changed {
            // This answer used the old filter; "not modified" would keep its result forever.
            repository.e_tag = None;
        }
        if let Some(pending) = pending {
            let notice = Notice {
                repository: id,
                name: repository.repository.clone(),
                pending,
            };
            self.notify(notice);
        }
    }

    // Notifications

    fn notify(&mut self, notice: Notice) {
        self.deferred
            .retain(|waiting| waiting.repository != notice.repository);
        if self.host.desktop_available() {
            self.deliver(notice);
        } else {
            self.host.info(&format!(
                "잠금 해제까지 알림 보류: {} {}",
                notice.name, notice.pending.latest
            ));
            self.deferred.push(notice);
            self.host.watch_desktop(true);
        }
    }

    fn deliver(&mut self, notice: Notice) {
        // The next check tries again when this one is not delivered.
        if self.host.notify(&notice) != Delivery::Delivered {
            return;
        }
        if let Some(index) = self.position(notice.repository) {
            releases::mark_notified(&mut self.repositories[index], &notice.pending.latest);
            self.save_repositories();
        }
    }

    fn desktop_may_have_changed(&mut self) {
        if (self.deferred.is_empty() && self.waiting_update.is_none())
            || !self.host.desktop_available()
        {
            return;
        }
        self.host.watch_desktop(false);
        // A program may have updated itself while the desktop was away.
        self.refresh_installed();
        for notice in std::mem::take(&mut self.deferred) {
            // Deleted or opened while the notification waited.
            let wanted = self.position(notice.repository).is_some_and(|index| {
                let repository = &self.repositories[index];
                let latest = Some(notice.pending.latest.as_str());
                repository.latest_version.as_deref() == latest
                    && repository.last_notified_version.as_deref() != latest
            });
            if wanted {
                self.deliver(notice);
            }
        }
        if let Some(update) = self.waiting_update.take() {
            self.ask_update(update);
        }
    }

    fn open_from_notification(&mut self, url: &str) {
        self.host
            .open_browser(url, &self.settings.release_browser_id);
        let found = self.repositories.iter_mut().find(|repository| {
            repository
                .latest_release_url
                .as_deref()
                .is_some_and(|latest| same(latest, url))
        });
        if let Some(repository) = found {
            releases::acknowledge(repository);
            self.save_repositories();
        }
    }

    fn open_release(&mut self, id: Uuid) {
        let Some(index) = self.position(id) else {
            return;
        };
        let repository = &mut self.repositories[index];
        let Some(url) = repository.latest_release_url.clone() else {
            return;
        };
        releases::acknowledge(repository);
        self.host
            .open_browser(&url, &self.settings.release_browser_id);
        self.save_repositories();
    }

    // Installed programs

    fn refresh_installed(&mut self) {
        self.programs = self.host.programs();
        for repository in &mut self.repositories {
            let program = installed::find(repository, &self.programs).cloned();
            releases::set_installed(repository, program);
        }
    }

    fn ask_program(&mut self, id: Uuid) {
        let Some(index) = self.position(id) else {
            return;
        };
        self.refresh_installed();
        let repository = &self.repositories[index];
        let mut titles: Vec<String> = self
            .programs
            .iter()
            .map(|program| installed::title(&program.name))
            .collect();
        titles.sort_by_key(|title| title.to_lowercase());
        titles.dedup_by(|a, b| same(a, b));
        let current = match &repository.installed {
            Some(program) => format!("{} {}", installed::title(&program.name), program.version),
            None => "없음".to_owned(),
        };
        let choices = [FIND_PROGRAM.to_owned(), NO_PROGRAM.to_owned()]
            .into_iter()
            .chain(titles.iter().cloned())
            .collect();
        self.dialogs.push_back(Dialog {
            yes: "닫기",
            choices,
            about: About::Program(id, titles),
            ..Dialog::message(
                format!("{} 설치된 앱", repository.repository),
                format!("이 저장소와 비교할 앱을 고르세요.\n현재: {current}"),
            )
        });
    }

    fn choose(&mut self, choice: usize) {
        let Some(About::Program(id, titles)) = self.dialogs.front().map(|dialog| &dialog.about)
        else {
            return;
        };
        let id = *id;
        let installed_app = match choice {
            0 => None,
            1 => Some(String::new()),
            _ => match titles.get(choice - 2) {
                Some(title) => Some(title.clone()),
                None => return,
            },
        };
        self.dialogs.pop_front();
        if let Some(index) = self.position(id) {
            self.repositories[index].installed_app = installed_app;
            // Which release counts as newest depends on the link.
            self.repositories[index].e_tag = None;
            self.refresh_installed();
            self.save_repositories();
        }
    }

    // Release notes

    fn open_notes(&mut self, id: Uuid) {
        let Some(index) = self.position(id) else {
            return;
        };
        self.refresh_installed();
        let repository = self.repositories[index].clone();
        self.dialogs.push_back(Dialog {
            yes: "Release 보기",
            no: "닫기",
            ..Dialog::question(
                format!("{} 변경 내용", repository.repository),
                "불러오는 중…",
                About::Notes(id),
            )
        });
        self.host.fetch_notes(self.request(repository));
    }

    fn notes_fetched(&mut self, id: Uuid, result: Result<Vec<Note>, &'static str>) {
        // Closed meanwhile when there is no such dialog.
        let Some(dialog) = self
            .dialogs
            .iter_mut()
            .find(|dialog| dialog.about == About::Notes(id))
        else {
            return;
        };
        (dialog.message, dialog.notes) = match result {
            Ok(found) if found.is_empty() => ("표시할 Release가 없습니다".to_owned(), Vec::new()),
            Ok(found) => (String::new(), notes::lines(&found)),
            Err(message) => (message.to_owned(), Vec::new()),
        };
    }

    // Settings

    fn save_settings(&mut self, mut settings: Settings, token: String) {
        settings.normalize();
        let token = token.trim().to_owned();
        if let Err(error) = self.store_settings(&settings, &token) {
            self.banner = "설정을 저장하지 못했습니다".to_owned();
            self.host.error(&format!("설정 저장 실패 | {error}"));
            return;
        }
        let filter_changed = settings.include_prereleases != self.settings.include_prereleases;
        self.settings = settings;
        self.token = token;
        self.settings_open = false;
        self.banner = "설정을 저장했습니다".to_owned();
        self.host.apply_theme(self.settings.theme_mode);
        self.host.schedule(self.settings.check_interval_minutes);
        if filter_changed {
            // The next check must look at every release again.
            for repository in &mut self.repositories {
                repository.e_tag = None;
            }
            self.save_repositories();
        }
    }

    fn store_settings(&self, settings: &Settings, token: &str) -> io::Result<()> {
        if !self.may_save_settings {
            return Err(io::Error::other("읽지 못한 파일을 덮어쓰지 않음"));
        }
        self.host.save_token(token)?;
        self.host.save_settings(settings)?;
        self.host.set_startup(settings.run_at_startup)
    }

    // Dialogs and updating the program itself

    fn ask_delete(&mut self, id: Uuid) {
        if let Some(index) = self.position(id) {
            self.dialogs.push_back(Dialog::question(
                "저장소 삭제",
                format!(
                    "{} 저장소 감시를 중지할까요?",
                    self.repositories[index].full_name()
                ),
                About::Delete(id),
            ));
        }
    }

    fn answer(&mut self, yes: bool) {
        let Some(dialog) = self.dialogs.pop_front() else {
            return;
        };
        match dialog.about {
            About::Delete(id) if yes => {
                self.repositories.retain(|repository| repository.id != id);
                self.deferred.retain(|notice| notice.repository != id);
                self.save_repositories();
            }
            About::Update(update) if yes => {
                self.banner = format!(
                    "GitHub Release Watcher {} 업데이트 다운로드 중…",
                    update.version
                );
                self.host
                    .info(&format!("앱 업데이트 다운로드 시작: {}", update.version));
                self.host.download_update(&update);
            }
            About::Update(update) => self.host.info(&format!(
                "사용자가 앱 업데이트를 나중으로 미룸: {}",
                update.version
            )),
            About::Notes(id) if yes => self.open_release(id),
            About::Nothing | About::Delete(_) | About::Notes(_) | About::Program(..) => {}
        }
    }

    fn update_checked(&mut self, result: Result<Option<Update>, &'static str>) {
        match result {
            Ok(Some(update)) if self.host.desktop_available() => self.ask_update(update),
            Ok(Some(update)) => {
                self.waiting_update = Some(update);
                self.host.watch_desktop(true);
            }
            Ok(None) => self.host.info(&format!(
                "앱이 최신 버전입니다: {}",
                env!("CARGO_PKG_VERSION")
            )),
            Err(message) => self
                .host
                .info(&format!("앱 업데이트 확인 건너뜀: {message}")),
        }
    }

    fn ask_update(&mut self, update: Update) {
        self.dialogs.push_back(Dialog {
            notes: notes::lines(&[Note {
                tag: format!("v{}", update.version),
                body: update.notes.clone(),
            }]),
            ..Dialog::question(
                "앱 업데이트",
                format!(
                    "GitHub Release Watcher {} 버전을 사용할 수 있습니다.\n지금 다운로드하고 업데이트할까요?",
                    update.version
                ),
                About::Update(update),
            )
        });
        self.host.show_window();
    }

    fn update_downloaded(&mut self, result: Result<PathBuf, &'static str>) {
        match result {
            Ok(installer) if self.host.start_installer(&installer) => {
                self.host.info("앱 업데이트 설치 프로그램 시작 완료");
                self.host.quit();
            }
            Ok(_) => {
                self.banner = "업데이트 설치 프로그램을 시작하지 못했습니다".to_owned();
                self.host.error("앱 업데이트 설치 프로그램 시작 실패");
            }
            Err(message) => {
                self.banner = message.to_owned();
                self.host
                    .error(&format!("앱 업데이트 다운로드 실패: {message}"));
                self.dialogs
                    .push_back(Dialog::message("앱 업데이트", message));
                self.host.show_window();
            }
        }
    }
}

/// Tells the user about a file that could not be read. Returns whether a new one may be written.
fn report<T>(
    host: &impl Host,
    dialogs: &mut VecDeque<Dialog>,
    what: &str,
    problem: io::Result<Loaded<T>>,
) -> bool {
    let (message, may_save) = match problem {
        Ok(Loaded::Broken(path)) => (
            format!(
                "{what} 파일이 손상되어 읽지 못했습니다. 원본은 아래 이름으로 보관했습니다.\n\n{}",
                path.display()
            ),
            true,
        ),
        Err(error) => (
            format!(
                "{what} 파일을 열지 못했습니다. 기존 내용을 지키기 위해 이번 실행에서는 저장하지 않습니다.\n\n{error}"
            ),
            false,
        ),
        Ok(_) => return true,
    };
    host.error(&format!("{what} 로드 실패 | {message}"));
    dialogs.push_back(Dialog::message("GitHub Release Watcher", message));
    may_save
}

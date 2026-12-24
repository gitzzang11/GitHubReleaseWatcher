//! Renders the window with sample data into PNG files without showing it.
//!
//! ```text
//! cargo run -p github-release-watcher --example preview -- FOLDER
//! ```

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use slint::{ComponentHandle, ModelRc, PhysicalSize, SharedString, VecModel};
use watcher_app::{App, MainWindow, NoteLine, NoteStyle, RepositoryRow, Status, Theme};

fn row(name: &str, owner: &str, badge: &str, status: Status, text: &str) -> RepositoryRow {
    RepositoryRow {
        id: name.into(),
        name: name.into(),
        full_name: format!("{owner}/{name}").into(),
        badge: badge.into(),
        status,
        status_text: text.into(),
        last_checked: "마지막 확인: 3분 전".into(),
        can_open: status != Status::NoReleases,
        installed: if status == Status::Update {
            "Flow Launcher 1.19.5".into()
        } else {
            "".into()
        },
    }
}

fn texts(items: &[&str]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(items.iter().map(|item| (*item).into())))
}

fn snapshot(window: &MainWindow, size: (u32, u32), path: &Path) {
    window.window().set_size(PhysicalSize::new(size.0, size.1));
    slint::platform::update_timers_and_animations();
    let pixels = window.window().take_snapshot().expect("snapshot");
    let file = File::create(path).expect("create png");
    let mut encoder = png::Encoder::new(file, pixels.width(), pixels.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(pixels.as_bytes()))
        .expect("write png");
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("output folder"));
    fs::create_dir_all(&folder).expect("output folder");
    let window = MainWindow::new().expect("window");
    let app = window.global::<App>();
    let rows = [
        row(
            "Flow.Launcher",
            "Flow-Launcher",
            "v1.19.5 → v1.20.0",
            Status::Update,
            "업데이트 있음",
        ),
        row(
            "GitHubReleaseWatcher",
            "gitzzang11",
            "v1.0.10",
            Status::Current,
            "최신",
        ),
        row(
            "PowerToys",
            "microsoft",
            "v0.98.1",
            Status::Checking,
            "확인 중",
        ),
        row(
            "a-repository-with-a-remarkably-long-name-that-does-not-fit-on-one-line",
            "someone",
            "release-2026.12.24-nightly → release-2026.12.25-nightly",
            Status::Failed,
            "GitHub 요청 한도에 도달했습니다",
        ),
        row("empty", "someone", "", Status::NoReleases, "Release 없음"),
    ];
    app.set_version("v2.0.0".into());
    app.set_last_check("마지막 전체 확인: 3분 전".into());
    app.set_themes(texts(&["시스템 기본", "라이트 모드", "다크 모드"]));
    app.set_intervals(texts(&["15분", "30분", "1시간", "3시간", "6시간"]));
    app.set_browsers(texts(&["Windows 기본 브라우저", "Google Chrome"]));
    app.set_theme_index(2);
    app.set_interval_index(1);
    app.set_run_at_startup(true);
    app.set_minimize_to_tray(true);
    app.set_token("sample-token".into());
    app.set_dialog_title("앱 업데이트".into());
    app.set_dialog_message(
        "GitHub Release Watcher 2.1.0 버전을 사용할 수 있습니다.\n지금 다운로드하고 업데이트할까요?".into(),
    );
    app.set_dialog_question(true);
    app.set_dialog_yes("예".into());
    app.set_dialog_no("아니요".into());
    let note = |style, text: &str| NoteLine {
        style,
        text: text.into(),
    };
    let mut notes = vec![
        note(NoteStyle::Version, "v2.1.0"),
        note(NoteStyle::Section, "새 기능"),
        note(
            NoteStyle::Item,
            "저장소의 변경 내용을 앱 안에서 볼 수 있습니다",
        ),
        note(NoteStyle::Section, "수정"),
    ];
    notes.extend((0..20).map(|_| {
        note(
            NoteStyle::Item,
            "fix: a long line that has to wrap onto the next one because it does not fit into the dialog at all",
        )
    }));

    for (theme, dark) in [("dark", true), ("light", false)] {
        window.global::<Theme>().set_dark(dark);
        for (label, size) in [("normal", (820, 720)), ("small", (620, 540))] {
            let shot = |name: &str| {
                snapshot(
                    &window,
                    size,
                    &folder.join(format!("{name}-{theme}-{label}.png")),
                );
            };
            app.set_repositories(ModelRc::default());
            app.set_summary("모든 저장소가 최신입니다".into());
            shot("empty");
            app.set_repositories(ModelRc::new(VecModel::from(rows.to_vec())));
            app.set_summary("업데이트 1개".into());
            shot("list");
            app.set_input_error("이미 등록된 저장소입니다".into());
            app.set_banner("Windows에 테스트 알림을 보냈습니다".into());
            app.set_address("https://github.com/microsoft/PowerToys".into());
            shot("messages");
            app.set_input_error("".into());
            app.set_banner("".into());
            app.set_address("".into());
            app.set_settings_open(true);
            shot("settings");
            app.set_settings_open(false);
            app.set_dialog_open(true);
            shot("dialog");
            app.set_dialog_notes(ModelRc::new(VecModel::from(notes.clone())));
            shot("notes");
            app.set_dialog_notes(ModelRc::default());
            app.set_dialog_choices(texts(&[
                "자동으로 찾기",
                "연결 안 함",
                "7-Zip",
                "Flow Launcher",
                "GitHub Release Watcher",
                "RP4 Recorder",
                "당근망가번역기",
                "Visual Studio Code",
                "Windows Terminal",
                "XMind",
            ]));
            app.set_dialog_question(false);
            app.set_dialog_yes("닫기".into());
            shot("programs");
            app.set_dialog_question(true);
            app.set_dialog_yes("예".into());
            app.set_dialog_choices(ModelRc::default());
            app.set_dialog_open(false);
        }
    }
}

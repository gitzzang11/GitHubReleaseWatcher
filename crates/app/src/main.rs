#![windows_subsystem = "windows"]

use std::path::Path;
use std::sync::Arc;

use watcher_app::MainWindow;
use watcher_app::controller::Event;
use watcher_app::identity::Identity;
use watcher_app::logger::Logger;
use watcher_app::ui::{self, Desktop};
use watcher_app::win::instance::Instance;
use watcher_app::win::window::error_box;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

fn main() {
    if let Err(error) = start() {
        error_box(&format!("프로그램을 시작하지 못했습니다.\n\n{error}"));
    }
}

fn start() -> Result<(), String> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let has = |name: &str| {
        arguments
            .iter()
            .any(|value| value.eq_ignore_ascii_case(name))
    };
    let folder = arguments
        .iter()
        .position(|value| value == "--data-dir")
        .and_then(|index| arguments.get(index + 1));
    let identity = match folder {
        Some(folder) => Identity::for_folder(Path::new(folder)).map_err(|e| e.to_string())?,
        None => Identity::installed().ok_or("LOCALAPPDATA 환경 변수가 없습니다.")?,
    };
    let background = has("--background");
    // Windows starting the program at sign-in must not pop up a window that is already running.
    let Some(instance) = Instance::acquire(&identity, !background) else {
        return Ok(());
    };

    let logger = Arc::new(Logger::new(identity.data.join("logs").join("app.log")));
    logger.info("앱 시작");
    let crash_logger = logger.clone();
    std::panic::set_hook(Box::new(move |panic| {
        crash_logger.error(&format!("처리되지 않은 앱 예외 | {panic}"));
    }));

    // SAFETY: the first COM call on this thread; notification clicks arrive through it.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|error| error.to_string())?;
    let window = MainWindow::new().map_err(|error| error.to_string())?;
    let desktop =
        Desktop::new(window, Arc::new(identity), logger).map_err(|error| error.to_string())?;
    instance.on_show(|| ui::send(Event::ShowWindow));
    ui::run(desktop, background, has("--test-notification"))
}

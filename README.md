# GitHub Release Watcher 2

관심 있는 GitHub 저장소에 새 Release가 올라오면 Windows 알림으로 알려 주는 앱입니다. C#으로 만든 1.x를 러스트로 다시 만들었고, .NET이나 Windows App SDK 없이 실행 파일 하나로 동작합니다.

## 1.x와의 관계

- 설정과 저장소 목록(`%LOCALAPPDATA%\GitHubReleaseWatcher`), GitHub Token(Windows 자격 증명 관리자)을 그대로 이어받습니다. 파일 형식이 같아 1.x로 되돌아가도 읽을 수 있습니다.
- 설치 프로그램은 같은 앱으로 인식되어 1.x 위에 업데이트되고, 1.x가 설치한 .NET 파일을 지웁니다.
- 1.x와 2.x는 동시에 실행되지 않습니다.
- 설정 창에서 **저장**을 누르지 않고 닫으면 바꾼 내용이 취소됩니다. 1.x에서는 종료할 때까지 남아 있었습니다.
- 설정이나 저장소 목록 파일이 손상되면 `.broken-1` 같은 이름으로 보관하고 알려 줍니다.

## 설치된 버전과 비교

Windows의 설치 목록에서 저장소의 GitHub 주소나 이름이 일치하는 앱을 찾으면, 설치된 버전이 최신 Release보다 낮을 때 업데이트가 있다고 표시합니다. 이름이 달라 찾지 못하면 저장소 카드의 "설치된 앱 연결"에서 직접 고릅니다. 연결된 앱이 없거나 버전을 비교할 수 없으면 마지막으로 확인한 Release를 기준으로 합니다.

## 실행 옵션

| 옵션 | 동작 |
|---|---|
| `--background` | 창을 띄우지 않고 트레이에서 시작합니다. |
| `--test-notification` | 시작하면서 테스트 알림을 보냅니다. |
| `--data-dir <폴더>` | 다른 데이터 폴더를 씁니다. 설치된 앱과 따로 실행되고, 자동 실행, Token, 알림 등록도 따로 관리합니다. |

## 빌드

Visual Studio 없이 LLVM 도구만으로 빌드합니다.

1. [rustup](https://rustup.rs)을 설치합니다. 필요한 도구 버전은 `rust-toolchain.toml`에 있습니다.
2. [llvm-mingw](https://github.com/mstorsjo/llvm-mingw/releases) `ucrt-x86_64`를 풀고 `bin` 폴더를 `PATH`에 넣습니다.
3. `%USERPROFILE%\.cargo\config.toml`에 도구 위치를 적습니다.

   ```toml
   [target.x86_64-pc-windows-gnullvm]
   linker = "<llvm-mingw>/bin/x86_64-w64-mingw32-clang.exe"
   rustflags = ["-Cdlltool=<llvm-mingw>/bin/llvm-dlltool.exe"]
   ```

4. 테스트하고 설치 프로그램을 만듭니다. 설치 프로그램에는 [Inno Setup 6](https://jrsoftware.org/isinfo.php)가 필요합니다.

   ```powershell
   cargo test --workspace
   .\installer\build-installer.ps1
   ```

결과는 `artifacts\installer`에 생깁니다. 화면만 그림으로 보려면 `cargo run -p github-release-watcher --example preview -- <폴더>`를 실행합니다.

## 배포

앱은 `gitzzang11/GitHubReleaseWatcher`의 최신 정식 Release에서 업데이트를 찾습니다. 1.x 사용자도 같은 방식으로 2.x를 받습니다. 태그는 `v2.0.1` 형식이어야 하고, 아래 두 파일을 이름 그대로 올려야 합니다.

- `GitHubReleaseWatcher-Setup-2.0.1.0.exe`
- `GitHubReleaseWatcher-Setup-2.0.1.0.exe.sha256`

Release 설명은 앱 업데이트 확인창에 보입니다. `## 새 기능`, `## 수정` 제목 아래에 목록으로 적으면 나눠서 보여 줍니다.
버전은 `Cargo.toml`의 `[workspace.package]`에서 바꿉니다.

## 구성

| 폴더 | 역할 |
|---|---|
| `crates/core` | 저장 형식, GitHub 응답 처리, 알림 판단, 업데이트 검증 |
| `crates/app/src/controller.rs` | 사용자와 Windows에서 온 일에 대한 앱의 동작 |
| `crates/app/src/win` | Windows 기능 호출 |
| `crates/app/ui` | Slint 화면 |
| `installer` | Inno Setup 설치 프로그램 |

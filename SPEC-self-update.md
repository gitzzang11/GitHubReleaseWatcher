# Spec: Self Update

## Objective

GitHub Release Watcher가 시작될 때 자신의 최신 정식 GitHub Release를 확인하고, 현재 설치된 버전보다 새 버전이 있으면 사용자 동의를 받아 안전하게 업데이트한다.

사용자 흐름:

1. 앱 시작 후 기본 기능을 방해하지 않는 비동기 작업으로 최신 정식 Release를 조회한다.
2. 새 버전과 Windows x64 설치 파일이 있으면 버전 정보를 포함한 확인 창을 표시한다.
3. 사용자가 동의하면 설치 파일과 제공되는 SHA-256 파일을 임시 폴더에 다운로드한다.
4. SHA-256이 일치할 때만 설치 프로그램을 실행하고 앱을 정상 종료한다.
5. 거절하거나 확인에 실패하면 현재 앱을 계속 사용한다.

## Tech Stack

- C# / .NET 10
- WPF
- `HttpClient` 및 GitHub Releases REST API
- Inno Setup 설치 프로그램
- MSTest 4

외부 업데이트 라이브러리는 추가하지 않는다.

## Commands

```powershell
dotnet restore GitHubReleaseWatcher.slnx
dotnet test GitHubReleaseWatcher.slnx -c Release --no-restore
dotnet build src\GitHubReleaseWatcher\GitHubReleaseWatcher.csproj -c Release --no-restore
.\installer\build-installer.ps1
```

## Project Structure

```text
src/GitHubReleaseWatcher.Core/
  Models/                  업데이트 Release와 자산을 나타내는 순수 모델
  Services/                버전 비교 및 설치 자산 선택 로직
src/GitHubReleaseWatcher/
  Services/                GitHub 조회, 다운로드, 검증, 설치 실행
  App.xaml.cs              시작 시 업데이트 확인과 앱 종료 조정
tests/GitHubReleaseWatcher.Tests/
  SelfUpdate*.cs           버전 판정과 자산 선택 단위 테스트
SPEC-self-update.md        이 기능의 동작 계약
```

## Code Style

nullable reference types와 기존 파일 범위 네임스페이스를 유지한다. 네트워크·프로세스 실행과 순수 판정 로직을 분리한다.

```csharp
var decision = SelfUpdatePolicy.Evaluate(currentVersion, release);
if (!decision.IsUpdateAvailable)
{
    return;
}
```

비동기 I/O 메서드는 `Async` 접미사를 사용하고 `CancellationToken`을 전달한다. 사용자 메시지는 한국어로 제공하고 내부 오류는 기존 `FileLogger`에 기록한다.

## Testing Strategy

- 단위 테스트: 현재/최신 버전 비교, `v` 접두사, 동일·이전 버전, 잘못된 태그, 정확한 x64 설치 파일과 체크섬 선택
- 통합 경계: 실제 네트워크와 설치 프로그램 실행은 테스트에서 수행하지 않고 `HttpMessageHandler` 또는 작은 인터페이스 경계로 대체한다.
- 회귀 검증: 전체 MSTest 모음과 WPF Release 빌드를 실행한다.
- 수동 검증: 현재 버전을 낮춘 테스트 빌드 또는 진단 인수를 이용해 안내 창, 다운로드, 해시 검증, 설치 실행 흐름을 확인한다.

## Boundaries

- Always:
  - 정식 Release만 자동 업데이트 대상으로 사용한다.
  - HTTPS GitHub 다운로드 URL만 허용한다.
  - 체크섬 자산이 제공되면 실행 전에 반드시 검증한다.
  - 다운로드 파일은 `%LOCALAPPDATA%\GitHubReleaseWatcher\updates` 아래 버전별 경로에 저장한다.
  - 사용자가 거절하거나 오류가 발생해도 감시 기능은 계속 동작한다.
  - 새 동작은 실패하는 단위 테스트부터 작성한다.
- Ask first:
  - 사용자 확인 없는 무인 설치
  - 외부 패키지 추가
  - GitHub 커밋, 태그, Release 배포
- Never:
  - 초안 또는 프리릴리스를 자동 설치한다.
  - 해시 불일치 파일을 실행한다.
  - GitHub 이외의 다운로드 호스트로 리디렉션된 실행 파일을 신뢰한다.
  - 기존 설정이나 저장소 목록을 삭제한다.

## Success Criteria

- 현재 버전보다 높은 SemVer Release만 업데이트로 판정한다.
- Release에서 `GitHubReleaseWatcher-Setup-<version>.exe`와 대응하는 `.sha256`을 정확히 선택한다.
- 새 버전이 없거나 API가 실패하면 창을 띄우지 않고 앱이 정상 동작한다.
- 새 버전이 있으면 사용자가 설치 또는 취소를 선택할 수 있다.
- 설치 선택 시 진행 상태를 표시하고 UI를 중복 조작할 수 없게 한다.
- 해시가 일치한 설치 파일만 실행한다.
- 설치 프로그램 시작 성공 후에만 앱을 종료한다.
- 모든 단위 테스트와 WPF Release 빌드가 통과한다.

## Open Questions

없음. 위 가정대로 첫 구현은 시작 시 한 번 확인하고 사용자 동의형 업데이트로 제한한다.

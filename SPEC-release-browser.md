# Spec: Release Browser Selection

## Objective

사용자가 Release 페이지를 열 브라우저를 설정에서 선택할 수 있게 한다. Windows 기본 브라우저는 항상 제공하며, Microsoft Edge, Google Chrome, Mozilla Firefox, Brave 중 현재 PC에 설치된 브라우저만 추가로 표시한다.

Release 카드의 `Release 보기`, Windows/트레이 알림 클릭 등 앱에서 Release URL을 여는 모든 경로는 같은 설정을 사용한다. 저장된 브라우저가 삭제되거나 실행할 수 없으면 Windows 기본 브라우저로 안전하게 대체한다.

## Tech Stack

- C# / .NET 10 / WPF / MVVM
- Windows Registry의 `App Paths`를 이용한 브라우저 감지
- MSTest 4
- 외부 패키지 추가 없음

## Commands

```powershell
dotnet test GitHubReleaseWatcher.slnx -c Release --no-restore
dotnet build src\GitHubReleaseWatcher\GitHubReleaseWatcher.csproj -c Release --no-restore
.\installer\build-installer.ps1
```

## Project Structure

```text
src/GitHubReleaseWatcher.Core/Models/AppSettings.cs
  선택한 브라우저 ID 저장
src/GitHubReleaseWatcher.Core/Services/
  URL과 브라우저 선택을 안전한 실행 계획으로 변환하는 순수 로직
src/GitHubReleaseWatcher/Services/
  설치 브라우저 감지 및 Process 실행
src/GitHubReleaseWatcher/ViewModels/MainViewModel.cs
  선택지와 저장 설정 바인딩
src/GitHubReleaseWatcher/MainWindow.xaml
  설정 서랍의 브라우저 ComboBox
tests/GitHubReleaseWatcher.Tests/
  선택·대체·URL 검증 단위 테스트
```

## Code Style

기존 nullable, 파일 범위 네임스페이스, MVVM 바인딩 방식을 유지한다. 브라우저 선택지는 명시적인 모델로 표시한다.

```csharp
var plan = BrowserLaunchPolicy.Create(releaseUrl, selectedBrowserId, availableBrowsers);
if (plan is null)
{
    return;
}
```

ComboBox는 `DataTemplate`로 `DisplayName`을 표시하고, 보이는 라벨과 `AutomationProperties.LabeledBy`를 연결한다.

## Testing Strategy

- 선택한 설치 브라우저가 있으면 해당 실행 파일과 URL 인수를 사용한다.
- `system` 선택은 Windows 기본 연결 프로그램을 사용한다.
- 저장된 브라우저가 없거나 삭제됐으면 `system`으로 대체한다.
- HTTPS가 아닌 URL은 실행 계획을 만들지 않는다.
- 전체 MSTest와 WPF Release 빌드를 회귀 검증한다.
- 설정 서랍에서 키보드로 선택·저장한 뒤 실제 Release 열기를 수동 검증한다.

## Boundaries

- Always:
  - Windows 기본 브라우저 선택지를 첫 항목으로 제공한다.
  - 설치가 확인된 브라우저만 목록에 표시한다.
  - URL은 별도 인수로 전달해 명령줄 문자열 결합을 피한다.
  - HTTPS Release URL만 연다.
  - 선택 브라우저 실행 실패 시 기본 브라우저로 한 번 대체한다.
  - 기존 설정 JSON과 하위 호환한다.
- Ask first:
  - 사용자가 임의 `.exe` 경로를 직접 지정하는 기능
  - 외부 패키지 추가
  - 커밋, 태그, GitHub Release 배포
- Never:
  - 레지스트리의 전체 명령 문자열에 URL을 이어 붙여 실행한다.
  - 존재하지 않는 저장 브라우저 때문에 Release 페이지 열기를 실패시킨다.
  - 기존 자동 업데이트·알림 기능을 변경한다.

## Success Criteria

- 설정 서랍에서 `Windows 기본 브라우저`와 설치된 지원 브라우저를 선택할 수 있다.
- 선택은 저장 후 앱 재시작에도 유지된다.
- 카드와 알림에서 여는 모든 Release 페이지가 같은 선택을 따른다.
- 선택 대상이 없어지거나 실행에 실패하면 Windows 기본 브라우저로 열린다.
- ComboBox에 보이는 라벨, 키보드 조작, 접근성 이름이 제공된다.
- 앱 버전은 `1.0.7`이며 전체 테스트·빌드·설치 프로그램 생성이 성공한다.

## Open Questions

없음. 첫 구현은 임의 실행 파일 선택 없이 위 네 브라우저와 Windows 기본값을 지원한다.

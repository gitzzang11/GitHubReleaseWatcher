# Release Browser Selection Tasks

- [x] Task 1: Add browser launch policy tests and Core models
  - Acceptance: HTTPS URLs create safe launch plans; selected, system, unavailable, and invalid URL cases behave as specified.
  - Verify: Focused `BrowserLaunchPolicyTests` fails before implementation and passes afterward.
  - Files: Core model/policy files and `tests/GitHubReleaseWatcher.Tests/BrowserLaunchPolicyTests.cs`.

- [x] Task 2: Implement installed browser discovery and launch fallback
  - Acceptance: Windows default is always present; supported installed browsers are detected and de-duplicated; failed explicit launch retries with system default.
  - Verify: WPF Release build and service-level tests around testable discovery inputs/launch planning.
  - Files: WPF browser catalog/service files and related tests/helpers.

- [x] Task 3: Persist and apply the browser setting
  - Acceptance: `system` is the backward-compatible default; unavailable stored IDs normalize; card and notification paths share the selection.
  - Verify: settings tests plus focused source/build validation.
  - Files: `AppSettings.cs`, `MainViewModel.cs`, `App.xaml.cs`, browser service call sites.

- [x] Task 4: Add the accessible settings ComboBox
  - Acceptance: visible label, `DataTemplate`, UI Automation label, keyboard selection, and helper text are present in the existing drawer.
  - Verify: WPF XAML build and manual keyboard check.
  - Files: `MainWindow.xaml` and any display converter/template support.

- [x] Task 5: Bump version and document behavior
  - Acceptance: version is `1.0.7`; README explains browser choices and fallback.
  - Verify: project metadata and README inspection.
  - Files: project file and `README.md`.

- [x] Task 6: Run regression, UI checklist, and package verification
  - Acceptance: full tests pass, WPF Release build has no warnings/errors, UI checklist passes, and v1.0.7 installer/hash are produced.
  - Verify: commands from the approved spec plus manual installed-app test.
  - Files: no production changes unless verification exposes a defect.

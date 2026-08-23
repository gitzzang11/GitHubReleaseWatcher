# Self Update Tasks

- [x] Task 1: Add update policy tests and Core models
  - Acceptance: Newer stable tags are detected; equal/older/malformed/prerelease inputs are rejected; exact installer and checksum assets are selected.
  - Verify: Run the focused `SelfUpdatePolicyTests` and observe RED before implementation, then GREEN.
  - Files: `tests/GitHubReleaseWatcher.Tests/SelfUpdatePolicyTests.cs`, Core model and policy files.

- [x] Task 2: Add the GitHub latest-release API boundary
  - Acceptance: The official latest endpoint is parsed into Core models and HTTP/JSON failures return a non-throwing result.
  - Verify: Run focused `SelfUpdateClientTests` with stub handlers.
  - Files: Core API service/interface files and `tests/GitHubReleaseWatcher.Tests/SelfUpdateClientTests.cs`.

- [x] Task 3: Securely download and verify the installer
  - Acceptance: Files are stored in the version cache, only trusted HTTPS GitHub redirects are accepted, and mismatched/missing checksums cannot be launched.
  - Verify: Focused tests use temporary files and stub HTTP responses; no external network or installer execution.
  - Files: WPF update installer service plus testable Core hash/URI policy helpers and tests.

- [x] Task 4: Integrate the startup update flow
  - Acceptance: Check runs once, prompt waits for an unlocked desktop, decline/failure leaves the app running, and successful installer launch exits the app.
  - Verify: WPF Release build plus diagnostic/manual run and app log inspection.
  - Files: `App.xaml.cs`, update coordinator/service files, optionally `MainViewModel.cs` for status text.

- [x] Task 5: Update version and documentation
  - Acceptance: Project version is `1.0.6`; README explains automatic update behavior, checksum verification, and user consent.
  - Verify: Inspect version metadata and build the installer.
  - Files: WPF project file and `README.md`.

- [x] Task 6: Run complete regression and package checks
  - Acceptance: Full suite passes, WPF Release build has no errors, installer filename/version are correct, and SHA-256 is recorded.
  - Verify: Repository test, build, and installer commands from the approved spec.
  - Files: No source changes unless verification exposes a defect.

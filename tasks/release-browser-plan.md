# Release Browser Selection Implementation Plan

## Components and dependencies

1. **Browser launch policy (Core)**
   - Add a browser option model and a pure policy that validates HTTPS URLs.
   - Produce a system-default launch plan or a selected executable plus a separate URL argument.
   - Fall back to the system option when the saved browser ID is unavailable.

2. **Installed browser catalog (WPF Services)**
   - Detect Edge, Chrome, Firefox, and Brave from per-user/per-machine Windows `App Paths` registry entries and verified common install paths.
   - Return `Windows 기본 브라우저` first and de-duplicate executable paths.
   - Execute the Core launch plan; if a selected executable fails, retry once through the Windows default association.

3. **Settings and ViewModel integration**
   - Add `ReleaseBrowserId` with `system` as the backward-compatible default.
   - Expose available options and the selected ID from `MainViewModel`.
   - Normalize an unavailable stored selection to `system` during initialization and persist it with existing settings.
   - Route card and notification Release opens through the same browser service.

4. **Settings UI**
   - Add a visible `Release 페이지 브라우저` label and ComboBox to the existing settings drawer.
   - Render browser display names with a `DataTemplate`.
   - Associate the label with the control for UI Automation and preserve keyboard operation.

5. **Version, documentation, and packaging**
   - Bump the existing v1.0.6 worktree to v1.0.7.
   - Document the setting and fallback behavior.
   - Run the full suite, WPF Release build, and installer build.

## Implementation order

Core RED tests → Core policy GREEN → Windows catalog/service → settings/ViewModel → XAML → version/docs → complete verification.

## Risks and mitigations

- **Command injection:** never concatenate the URL into a command string; use `ProcessStartInfo.ArgumentList`.
- **Stale browser selection:** resolve against the current catalog every time and fall back to `system`.
- **Registry differences:** query user and machine hives plus both registry views; verify executable existence.
- **Duplicate entries:** de-duplicate by normalized executable path.
- **Existing JSON:** default missing/unknown setting values without rejecting the settings file.
- **UI overflow:** use the existing settings drawer width and ComboBox style with a wrapped helper line below it.

## Verification checkpoints

1. Focused policy tests demonstrate RED for selected browser, unavailable fallback, and invalid URL.
2. Focused tests pass after the minimum Core implementation.
3. WPF Release build validates registry and UI bindings.
4. Full suite passes without changing existing auto-update or notification tests.
5. Manual check saves a browser choice and opens a Release from both a card and an alert path.
6. v1.0.7 installer version, size, and SHA-256 are recorded.

## External boundary

Implementation and local verification do not include commit, push, tag, or GitHub Release publication.

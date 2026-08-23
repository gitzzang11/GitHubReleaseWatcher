# Self Update Implementation Plan

## Components and dependencies

1. **Release policy (Core)**
   - Add immutable update Release/asset/decision models.
   - Compare the running assembly version with a stable GitHub tag.
   - Select the exact versioned x64 installer and matching checksum asset.
   - Has no UI, filesystem, network, or process dependencies.

2. **GitHub update API (Core)**
   - Query `repos/gitzzang11/GitHubReleaseWatcher/releases/latest`.
   - Deserialize only the tag, draft/prerelease flags, page URL, and assets needed by the policy.
   - Reuse the existing `HttpClient` headers and timeout conventions.
   - Depends on the release models, not on WPF.

3. **Secure installer preparation (WPF Services)**
   - Download the installer and checksum under the app update cache.
   - Accept HTTPS downloads only when the final redirected host is GitHub-controlled.
   - Parse the checksum, calculate SHA-256, and reject mismatches.
   - Launch the verified installer with shell execution.
   - Depends on the selected update decision.

4. **Startup orchestration (WPF App)**
   - Run one self-update check after UI/service initialization without blocking normal repository monitoring.
   - Wait until the interactive desktop is available before presenting an update prompt.
   - Show the target version, obtain explicit consent, display download state, and exit only after the installer starts.
   - Log all skipped, accepted, successful, and failed outcomes.

5. **Release metadata and documentation**
   - Bump the project to `1.0.6` (the next version after the existing UI releases).
   - Document the self-update behavior and safety constraints in the README.

## Implementation order

Release policy tests and models → GitHub API tests and implementation → installer preparation service → startup orchestration → version/docs → full verification.

## Risks and mitigations

- **Malformed or unexpected GitHub assets:** exact file-name matching and strict version parsing.
- **Corrupt/tampered download:** require the matching checksum asset and compare SHA-256 before execution.
- **Redirect to an untrusted host:** validate both initial and final HTTPS hosts against a narrow allowlist.
- **Prompt while Windows is locked:** reuse `DesktopSessionService` to wait for an interactive session.
- **Update failure breaking monitoring:** catch and log the entire self-update flow; do not shut down unless installer launch succeeds.
- **Multiple prompts:** one coordinator task per process and the existing single-instance guard.

## Verification checkpoints

1. Focused policy tests fail before production types exist, then pass after implementation.
2. Focused API tests fail before the update endpoint exists, then pass with stubbed HTTP responses.
3. Download verification tests cover a matching hash, mismatch, missing hash, and untrusted redirect.
4. Full `dotnet test GitHubReleaseWatcher.slnx -c Release --no-restore` passes.
5. WPF Release build completes with zero errors.
6. A diagnostic run demonstrates the prompt/download/installer-launch path without publishing a new GitHub Release.

## External boundary

Implementation and local verification do not include a Git commit, tag, push, or GitHub Release. Those require separate user approval as defined in the approved spec.

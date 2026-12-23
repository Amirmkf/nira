# Release Notes

## [1.1.38] - 2026-12-23

### What's Changed
- Added direct SMB and WebDAV ISO streaming support for Blu-ray and DVD ISO images.
- Added an update indicator in the main UI (dot on the Settings nav item and an "Update" badge) and refined update check scheduling.
- Fixed Linux updates to install in place instead of re-downloading, with per-installer manifest entries and clearer error reporting in Settings.
- Improved Home library rendering performance for large libraries via incremental card mounting and lazy rendering.
- Updated dependencies.

## [1.1.36] - 2026-12-16

### What's Changed
- Switched macOS x64 builds to cross-compile on `macos-15` using prebuilt runtime libraries.
- Enabled automatic update manifest extraction and release notes support.
- Improved release packaging and CI workflow reliability.

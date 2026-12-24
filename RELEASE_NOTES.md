# Release Notes

## [1.1.40] - 2026-12-24

### What's Changed
- Added an interactive 5-step spotlight tour on first visit to Home, highlighting sidebar navigation, Manage Locations, Choose Files, library tabs (or onboarding when empty), and Queue & Favorites.
- Added an interactive 4-step spotlight tour on first video playback covering the Back button, left navigation rail, right playlist button, and playback controls/shortcuts.
- Added `?` guide buttons in the Home and player headers, plus **Home Guide** and **Playback Guide** replay controls in Settings.
- Improved playback control discoverability by softly showing the left navigation rail and right playlist peek button while controls are active, fading to full opacity on hover or focus.
- Added a clear Back button in the player header that returns you to the panel you launched the video from (Home, History, or Network) instead of closing the app or always jumping to Home.
- Restored your exact browsing location after playback—including the active tab, source filter, search query, folder path, loaded item count, and scroll position across Home, History, and Network.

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

# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## Unreleased

### Changed

- Saving a page takes one request to the bucket instead of four, and opening a page that was open lately takes none
- `render.yaml` runs the server in Frankfurt

## 0.1.2 - 2026-12-20

### Added

- Docker image for x64 and arm64 in the GitHub Container Registry
- `render.yaml` to run Recall on Render

### Fixed

- The server stops at once when systemd, Docker or a hosting platform asks it to
- Records of the journal stay in order however many are made within a millisecond

## 0.1.1 - 2026-12-20

### Added

- Ready builds for Linux (x64 and arm64) and macOS (Apple silicon)
- Links to the source code, releases and the list of problems in Settings, under About
- One request for a star, for those who have opened Recall on three different days

### Changed

- The server finds the web interface in the `web` folder next to it
- Building from source without `--release` is three times faster

## 0.1.0 - 2026-12-20

The first public version.

### Added

- Storage in S3 or a folder, without a database
- Search in Russian and English, with answers that fit a token budget
- Links and relations between pages
- `recall` command, Markdown import and export
- MCP server
- HTTP server with OpenID Connect sign-in, roles, invites and shared links
- Web interface with a Markdown editor, in English and Russian
- Projects: access for chosen people, deletion with 30 days to restore
- Journal of actions
- Folders for pages, kept by import and export
- Menus on right click for pictures, links, pages and folders
- Size and caption of pictures
- Colors for code in 34 languages, a choice of language and a button that copies the code
- Export of a page to Markdown or PDF, and import of Markdown files, in the web interface
- Export and import of a whole project, as a Recall archive or as Markdown files
- Graph of links between pages
- Tags in the text, such as `#work/plans`: suggestions, a page of tags, search, renaming everywhere
- Shortcuts for common actions, which can be changed in the settings
- Settings in one window, kept in the account
- Themes: Recall, Ayu, Catppuccin, Gruvbox, Nord and Rosé Pine, each light and dark
- Legal information with the licenses of everything Recall is built with

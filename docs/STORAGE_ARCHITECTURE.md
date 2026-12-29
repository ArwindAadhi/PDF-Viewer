# Storage

Everything lives in the app's own data folder (`%LOCALAPPDATA%\<app id>`; `OFFLINEPDF_DATA` moves it for tests). Documents stay
where the user keeps them; the app stores only facts about them.

| What | Where | Bound |
|---|---|---|
| Library: documents, tags, collections, bookmarks, reading positions, conversion history, settings, unsaved edits | `library.db` (SQLite, WAL) | grows with use |
| Full text of indexed documents | table `page_text` (FTS5) in the same file | only after "Make text searchable" |
| First-page previews | `cache/previews` | setting, 256 MB by default |
| Thumbnails | `cache/thumbs` | half of that |
| Drawn pages | memory | setting, 256 MB by default |
| Placed pictures and signatures | `images` | kept until removed by hand |
| Files of a running conversion | `convert/job-*` | deleted at the end and at the next start |
| Libraries replaced by a restore | `backups` | kept until removed by hand |

- **Identity:** a document is its path. If a new path has the size, time and kind of an entry whose file is gone (on a drive
  that is connected), the entry follows the file with its tags and history. A missing file can also be found by hand.
- **Migrations:** numbered, each in one transaction, after a copy of the database was made. A database from a newer
  version is refused.
- **Damage:** checked at start (`quick_check`); a damaged file is kept under another name and a new one started, with a message.
- **Backup and restore:** Settings, Storage. A restore checks the backup as a copy, keeps the current library in `backups`,
  and changes nothing if the backup is not usable.
- **Writing documents:** to a temporary file in the target folder, checked with the engine, then renamed.
- **Clearing the cache** removes only files that the app itself named.

3000 small PDFs on this PC: added in 4.0 s, list opens in 0.4 to 0.9 s, search 0.05 s (single runs, `tests/ui/library.mjs`).

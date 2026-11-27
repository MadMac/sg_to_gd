# sg_to_gd

A tool that syncs a Storygraph export into a target reading tracker (Goodreads or Hardcover). Storygraph is the source of truth for what should be on the target's to-read shelf.

## Language

**Book**:
The conceptual work (e.g. "Pride and Prejudice") in the Hardcover catalog. Identified by a `book_id`.
_Avoid_: edition, work

**Edition**:
A specific published version of a Book — ISBN, publisher, format. In Hardcover, editions are what carry ISBNs and what a shelf entry points at (`edition_id`).
_Avoid_: book, version

**Shelf**:
An entry in the user's own Hardcover library (`user_books`): one Book with a reading status (Want to Read, Currently Reading, Read, Paused, Did Not Finish, Ignored) and an edition. Goodreads' "bookshelf" concept maps onto these status shelves.
_Avoid_: list (a Hardcover custom list is a different thing — book-level, no edition), library row

**Target**:
The service being synced to: Goodreads (CSV-based) or Hardcover (CSV-based, with an optional read-only API fallback).
_Avoid_: destination

**Sync**:
The flow of diffing Storygraph to-read rows against the target and producing the export of missing books.
_Avoid_: import

**Plan**:
The set of suggested resolutions (manual review verdicts plus API resolutions) built before anything is exported. Nothing is exported until the plan is confirmed.
_Avoid_: diff, export list

**Ambiguous match**:
A Storygraph row whose ISBN is not in the target CSV and that fuzzy-matches two or more target rows above the threshold — a conflict the CSV alone cannot decide.
_Avoid_: conflict (vague), duplicate (a confirmed same-book case)

**API resolution**:
The read-only Hardcover API's answer for an unresolved row: a suggested verdict (keep/skip) plus evidence (shelf status, edition, permanent link). Never applied without user confirmation in the TUI; auto-applied in CLI mode.
_Avoid_: sync result, API verdict

**Live shelf check**:
The lazy, once-per-run, cached fetch of the user's own shelves (`me.user_books`, all statuses) used to catch books the Hardcover CSV export missed (e.g. stale export or different edition's ISBN).
_Avoid_: shelf sync, library fetch

**Edition switch**:
Setting a Shelf entry's Edition to the catalog Edition carrying the Storygraph row's ISBN. Only possible via the API (`update_user_books_by_pk` with `_set: { edition_id }`, needs `write:library`) — never via CSV. Applied only after user confirmation.
_Avoid_: edition change (ambiguous), CSV edition edit

**API add**:
Creating a new Shelf entry (Want to Read) via the API (`insert_user_books_one`, needs `write:library`) for a Book the catalog resolved but that is not on any shelf yet. Distinct from an edition switch, which modifies an existing entry.
_Avoid_: import, CSV add, shelf insert

**Canonical shelf**:
The end state a Hardcover sync aims for: one Shelf entry per Book, pointing at the catalog Edition carrying the Storygraph row's ISBN — no duplicate entries, no wrong-edition entries.
_Avoid_: clean library, deduplicated shelf

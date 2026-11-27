# sg_to_gd

Simple script that reads CSVs from Goodreads and Storygraph and makes a CSV file that contains books that are not in Goodreads to-read list but are in Storygraph

## Usage

```
sg_to_gd                                  # interactive TUI
sg_to_gd <goodreads_file> <storygraph_file>                          # Goodreads mode (default)
sg_to_gd goodreads <goodreads_file> <storygraph_file>
sg_to_gd hardcover <hardcover_file> <storygraph_file> [--no-api] [--no-write] [--dedup] [--add-via-api] [--audit-log <path>]
```

Hardcover mode writes the export in full Storygraph format (`export_hardcover_<date>.csv`), ready to import into Hardcover.

## Hardcover sync: aiming for a canonical shelf

The Hardcover sync aims for a **canonical shelf**: one entry per book, pointing at
the edition that carries the Storygraph ISBN — no duplicate entries, no
wrong-edition entries. The Hardcover CSV diff is always the first choice for the
export. When a Hardcover API token is available, **every** Storygraph row is also
resolved against the Hardcover catalog and your live shelves (not just ISBNs
missing from the CSV — a matched row can still sit on your shelf under a
different edition, or as duplicate entries):

- books found on your **live shelf** are left out of the export as already owned,
- shelf entries pointing at a **different edition** are switched to the Storygraph
  edition (status/rating/review are kept),
- **duplicate shelf entries** for the same book are removed (default on in the TUI;
  the survivor is the entry on the target edition, else the one with the most data;
  the deleted row's rating/review/progress are lost, the reading journal survives),
- catalog-only hits are added to **Want to Read** on the Storygraph edition (default
  on in the TUI) or kept in the export annotated with the resolved book/edition,
- anything the API cannot find keeps the CSV verdict and stays in the export.

In the TUI the API check runs in the background while the UI stays responsive. The
duplicate-review screen shows **one recommendation per book** with the consequence
of each action (`Enter` accepts the recommendation, `a` accepts all, `y`/`n` override,
`e`/`x`/`d` toggle switch/add/delete per book), and a **preview screen** lists
everything that will happen before anything is applied — destructive deletes only
ever run after you confirm there. Press `?` on any screen for this explanation.
Run options on the file-selection screen: `t` API fallback on/off, `w` all writes
on/off, `d` dedup deletes on/off (both default on). Without a token the run is
CSV-only: no shelf check, switches, dedup, or adds. In the CLI the suggestions are
applied automatically and a summary line is printed.

Setup: put your token in `.env` or set `HARDCOVER_API_TOKEN`. The token needs
the read scopes `read:me`, `read:library`, `read:catalog` — create one with those
pre-selected here:

https://hardcover.app/account/api/keys/new?scope=read:me+read:library+read:catalog

### Edition switch and shelf dedup (optional writes)

CSV cannot change which edition an existing shelf entry points at (the export has no
edition IDs and the importer duplicates instead of retargeting), so with the extra
`write:library` scope the tool can fix this via the API:

- when a book is found on your live shelf under a **different edition**, the shelf
  entry's edition is switched to the catalog edition carrying the Storygraph ISBN
  (`update_user_book(id:, object: { edition_id: … })` — status/rating/review are
  preserved); the row stays out of the CSV export so it is not re-imported,
- when the same book has **several shelf entries**, the extra ones are deleted
  (`delete_user_book(id:)`, irreversible for the row) so only one entry remains.
  The survivor is an entry already on the target edition if one exists, otherwise
  the entry with the most data (review, rating, recent activity).

Create a token with all four scopes pre-selected here:

https://hardcover.app/account/api/keys/new?scope=read:me+read:library+read:catalog+write:library

A read-only token still works: the fallback stays read-only and a warning names the
missing `write:library` scope. In the TUI the planned writes are part of each book's
recommendation on the review screen (`e`/`x`/`d` toggle switch/add/delete per book)
and are applied only after you confirm them on the preview screen ("what will
happen"). In the CLI edition switches are auto-applied; deletions require `--dedup`.

### Adding new books via the API

With `write:library`, `--add-via-api` adds Storygraph to-read books that are found in
the Hardcover catalog (but not on your shelf) directly to your Want to Read shelf via
`insert_user_book` — using the catalog edition carrying the Storygraph ISBN —
instead of leaving them in the CSV export. Added rows are excluded from the CSV;
rows the API can't resolve, and rows whose insert failed, stay in the CSV as the
fallback. The same Book listed twice is inserted only once.

Flags: `--no-api` forces pure CSV matching; `--no-write` disables all API writes;
`--dedup` additionally applies duplicate-shelf-entry deletions; `--add-via-api`
adds catalog-found books to Want to Read through the API; `--audit-log <path>`
writes a CSV log of the API resolutions and applied writes (verdict, evidence,
permanent `hardcover.app/id/...` links). In the TUI the same options are toggles on
the file-selection screen (`t`/`w`/`d`), all on by default except the API fallback
which needs a token.

API docs: https://docs.hardcover.app/ (endpoint `https://api.hardcover.app/v1/graphql`).

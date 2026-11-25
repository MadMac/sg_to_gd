# sg_to_gd

Simple script that reads CSVs from Goodreads and Storygraph and makes a CSV file that contains books that are not in Goodreads to-read list but are in Storygraph

## Usage

```
sg_to_gd                                  # interactive TUI
sg_to_gd <goodreads_file> <storygraph_file>                          # Goodreads mode (default)
sg_to_gd goodreads <goodreads_file> <storygraph_file>
sg_to_gd hardcover <hardcover_file> <storygraph_file> [--no-api] [--audit-log <path>]
```

Hardcover mode writes the export in full Storygraph format (`export_hardcover_<date>.csv`), ready to import into Hardcover.

## Hardcover API fallback (optional, read-only)

The Hardcover CSV diff is always the first choice. When a Hardcover API token is
available, ISBNs that are not found in the Hardcover CSV (including ambiguous
fuzzy matches) are additionally resolved against the Hardcover catalog and your
live shelves — read-only, no changes are written to your Hardcover account:

- books found on your **live shelf** are suggested/excluded as already owned (catches stale CSV exports and different-edition ISBNs),
- catalog-only hits stay in the export annotated with the resolved book/edition,
- anything the API cannot find keeps the CSV verdict.

In the TUI the API check runs in the background while the UI stays responsive, and the
suggestions appear pre-selected in the duplicate-review screen (press `t` on the
file-selection or review screen to toggle the fallback for the run). In the CLI
the suggestions are applied automatically and a summary line is printed.

Setup: put your token in `.env` or set `HARDCOVER_API_TOKEN`. The token only needs
the read scopes `read:me`, `read:library`, `read:catalog` — create one with those
pre-selected here:

https://hardcover.app/account/api/keys/new?scope=read:me+read:library+read:catalog

Flags: `--no-api` forces pure CSV matching; `--audit-log <path>` writes a CSV log of
the API resolutions (verdict, evidence, permanent `hardcover.app/id/...` links).

API docs: https://docs.hardcover.app/ (endpoint `https://api.hardcover.app/v1/graphql`).

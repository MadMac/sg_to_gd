# Issue Tracker: Local Markdown

This repository tracks issues as markdown files in `.scratch/<feature>/`.

## Creating a new issue

1. Create a directory: `mkdir -p .scratch/<feature-name>`
2. Create `index.md` inside it with the issue description
3. Add any supporting files (images, logs, etc.) in the same directory

## Issue lifecycle

- **Open**: Directory exists under `.scratch/`
- **Closed**: Move directory to `.scratch/closed/<feature-name>` or delete it

## Example structure

```
.scratch/
  add-export-format/
    index.md          # Issue description
    screenshot.png    # Supporting asset
  closed/
    fix-bug-123/      # Closed issue
      index.md
```

## PRs as a request surface

Not enabled. Issues are tracked via local markdown files only.

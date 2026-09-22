# Domain Documentation

This repository uses a **single-context** layout.

## Layout

- `CONTEXT.md` at repo root: Primary domain context
- `docs/adr/` at repo root: Architecture Decision Records

## Consumer Rules

When reading domain docs:

1. **Start with `CONTEXT.md`** at the repo root for overall project context
2. **Check `docs/adr/`** for architectural decisions
3. **Read in order**: ADRs are numbered; read them sequentially for full context

## Adding new domain docs

- Create `CONTEXT.md` at repo root if it doesn't exist
- Add new ADRs to `docs/adr/` as `NNNN-<title>.md` (e.g., `0001-use-rust-for-cli.md`)

# Configuration

For basic configuration instructions, see [this documentation](https://developers.openai.com/codex/config-basic).

For advanced configuration instructions, see [this documentation](https://developers.openai.com/codex/config-advanced).

For a full configuration reference, see [this documentation](https://developers.openai.com/codex/config-reference).

## Terminal document previews

Local HTML links open in the browser. Local Markdown links open with `glow -p`
when Glow is on the TUI's PATH. Codex uses Glow's default pager. Press `q` to return
to Codex.
The workspace sidebar renders remote Markdown, links with line numbers, and local
Markdown when Glow is unavailable. For a link with a line number, press `r` to
switch between the rendered document and the linked source line.
PDF previews require Poppler (`pdfinfo` and `pdftoppm` on the TUI's PATH) and
a terminal with image support. Use Page Up and Page Down to change pages.

## Lifecycle hooks

Admins can set top-level `allow_managed_hooks_only = true` in
`requirements.toml` to ignore user, project, and session hook configs while
still allowing managed hooks from requirements and managed config layers. This
setting is only supported in `requirements.toml`; putting it in `config.toml`
does not enable managed-hooks-only mode.

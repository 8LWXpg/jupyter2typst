# Refactor note: `src/md.rs`

## Goal

Fix Markdown to Typst conversion bugs, then simplify the emitter. Rendering should match Jupyter / VS Code.

## Constraints

- Keep the `markdown` crate and its `mdast` tree.
- Make small, targeted commits, one per step below, each with tests.
- Keep the signatures of `md_to_typst`, `sha1` and `html_to_typst` (used by `body.rs`).
- Out of scope: `katex.rs`, `math.rs`, HTML conversion, template changes.

## Steps

### 1. Paragraph separation

- Sibling blocks must be separated by a blank line: `"a\n\nb"` currently merges into one paragraph.
- This also applies inside block quotes and list items.
- Tight lists stay tight. Loose lists and spread items keep blank lines.

### 2. Footnotes and references

- Set `gfm_footnote_definition: false` and `gfm_label_start_footnote: false`.
- Collect all `Definition` nodes recursively. The first definition of an identifier wins.
- `LinkReference` becomes `#link("url")[children];`.
- `ImageReference` is handled like `Image`, using the definition's URL.
- `Definition` emits nothing.
- Delete `footnote_grep`, `footnote_def_parse` and the footnote arms.

Expected behavior:

| Input | Result |
| --- | --- |
| `[^1]` with `[^1]: some` | link to `some`, text `^1` |
| `[^1]: some *text*` | ordinary paragraph, not a definition |
| `[a][b]` with `[b]: url` | link to `url`, text `a` |

### 3. No panics on valid input

- Replace both `unreachable!()` fallbacks with a warning on stderr, and keep any child text.
- Local image paths (`![](fig.png)`) must emit `#image("fig.png")`.
- A missing attachment emits a warning and nothing else.
- A failed or unsupported download emits `#link("url")[url];`, not `#image("url")`.

### 4. Escaping and output syntax

- Add `[` and `]` to `typ::escape_content`.
- Escape a literal `1.` at the start of a line so it doesn't become a list.
- Pass all URLs and paths through `typ::escape_string`.
- Inline code: `#raw("...");` with `escape_string`.
- Code blocks: use a fence longer than the longest backtick run in the content (minimum 3).
- Use `#strong[..];`, `#emph[..];`, `#strike[..];`, `#link(..)[..];`. The `;` stops following text from attaching.
- Hard break: `" \\\n"` (Rust string literal).
- Headings must stay on one line.
- Ordered lists keep their start number (`3.`, `4.`, ...).

### 5. Emitter cleanup (no behavior change)

- Add `struct Renderer { definitions, attachments }` and remove the `FOOTNOTE_DEFINITIONS` and `ATTACHMENTS` statics.
- `block()` and `inline()` return `String`.
- The parent chooses the separator and indents with one `indent(&str)` helper. Remove the `level` parameter.
- For `math::block_latex_to_typst`, pass level `0` and join the lines with `\n`.

## Done when

- `cargo test` and `cargo clippy` pass.
- Expected strings in existing tests are updated only where the steps above change behavior.
- The notebooks in `test/` convert, and the output compiles with `typst` using `template/template.typ`.

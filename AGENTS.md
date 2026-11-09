# Repository rules

## UI alignment

Before presenting any UI change:

1. Run the alignment checks: `cargo test alignment_`.
2. Render the affected headless scenes with `cargo run -- --snap <file> --scene <scene>` and inspect them.
3. Confirm shared left edges for labels and the controls in their column, consistent padding and gaps, and no clipped fields or overlapping content.

If an alignment check fails, fix the layout rather than loosening the assertion. The tests live in `src/main.rs` and compare the `rect[0]` of the elements they name.

## Notes editor

The Notes editor must remain borderless: no textarea-style outline, background box or focus ring around the writing surface. Focus is shown by the caret and selection only.

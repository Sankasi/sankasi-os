# Store search results (BL1132)

The search list and Enter-key activation consume `StoreState::search_rows`.
The existing shared scorer ranks exact names/package IDs, name prefixes,
word prefixes, name substrings, package matches, typo matches, then summaries.
Every query word must match; capitalization and surrounding whitespace do not
change relevance. An empty query shows no search rows.

Catalog entries are scored before duplicate package names are removed, so a
companion desktop entry's summary cannot hide the app's exact name. The best
matching catalog metadata wins for that package, including when its result is
opened. Package-cache and apt fallback
entries must pass the same scorer; they cannot enter the list with an arbitrary
fallback score after failing the query. Catalog and package rows share the final
relevance order. Ties use case-insensitive display name, then package name.

A catalog has an immutable revision assigned when it is constructed. Search
results and spelling vocabulary are memoized against that revision, not the
number of apps. Replacing metadata during a background refresh invalidates both
even when the count stays the same. Installation state and the filter/sort chips
are still applied on every call; display truncation follows relevance sorting.

`apps/store/tests/bl1132_search_results.rs` injects a catalog and a package-cache
builder, and supplies canned apt answers. It checks the actual UI rows without
a Wayland server, network, PackageKit daemon, or host apt catalog. The test
constructor uses an injected empty package-cache builder rather than starting a
real PackageKit query. Run:

```sh
cargo test -p sankasi-store --test bl1132_search_results
cargo test -p sankasi-store --lib -- --test-threads=1
cargo test -p sankasi-store --test bl464_search_ranking_installed_badge
```

The assignment references `docs/design/look-and-feel.md §Store`; the version at
the start of this change has no Store section. This change keeps the existing
scoring priorities and corrects how the visible result list applies them.

Validation on the build host after preserving the incoming BL653 refresh tests: 268 library tests, seven BL1132 headless integration tests,
and seven existing BL464 search integration tests passed (282 total). Before
the fix, the regressions reproduced an exact app hidden by companion metadata,
an unrelated raw package admitted despite a missing query word, and equal-score
results that changed with catalog insertion order. The refresh tests assert the
new names and result order after replacing a catalog with the same number of
entries, and ensure spelling suggestions no longer refer to removed metadata.

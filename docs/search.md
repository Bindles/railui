# Search, ranking, and CJK

This page explains how railui search works and why it is built this way. For
the schema keys, see [schema-format.md](schema-format.md). For current limits,
see [limitations.md](limitations.md).

## How search works

Searchable `text` and `long_text` fields are indexed with two FTS5
external-content tables. Generated migrations create both tables and update
both from the same insert, update, and delete triggers:

- `railui_fts_<table>` uses `unicode61 remove_diacritics 2`. It keeps the
  original Latin prefix behavior.
- `railui_fts_<table>_cjk` uses `trigram remove_diacritics 2`. It matches
  substrings of three or more characters, so a search for `东京塔` finds
  `东京塔的早晨` and a search inside a longer CJK span also works.

The search input is trimmed and parsed into runs of Unicode letters, digits,
and underscores. Input wrapped in double quotes becomes a phrase. Every term
is quoted before it reaches FTS5, so FTS operators in user input are treated as
text. Punctuation-only input returns an empty result.

The data layer then picks one of three paths:

1. **Normal text:** terms without CJK characters use the `unicode61` table as
   quoted prefix tokens joined with AND.
2. **CJK substring:** input that contains CJK characters uses the trigram
   table when every term has at least three characters and the trigram table
   exists.
3. **Fallback scan:** input with one- or two-character CJK terms, or a database
   created before the trigram table existed, uses a bound-parameter substring
   scan over the searchable columns. Short terms cannot use an FTS5 trigram
   index because a trigram needs three characters.

A CJK term is any character in the CJK, Hiragana, Katakana, Bopomofo, Hangul,
or compatibility ranges recognized by `railui-data`.

## Ranking controls

Each searchable field has an optional `search_weight` number in `schema.json`.
The default is `1.0` and values must be finite and greater than `0`. The CLI
accepts the same control as `:weight=<number>` on a `:searchable` field:

```json
{
  "name": "title",
  "type": "text",
  "required": true,
  "unique": false,
  "searchable": true,
  "in_list": true,
  "search_weight": 4.0
}
```

```bash
railui generate resource Post \
  title:text:required:searchable:weight=4 \
  body:long_text:searchable \
  published:boolean:default=false
```

With an active search and no explicit column sort, the page query orders by:

```sql
bm25("railui_fts_posts", 4.0, 1.0) ASC, "posts"."id" DESC
```

FTS5 `bm25()` returns a negative score where more relevant rows are lower, so
the query sorts ascending. Weights are passed in the same order as the
searchable fields in the FTS5 table. Ties fall back to newest id first. Clicking
a table header or giving `ListQuery` an explicit `Sort` uses that column instead
and ignores relevance.

The fallback scan uses a coarse score: each matching field adds its search
weight once per query term, with higher totals first and newest id as the
tiebreaker.

Changing a weight in `schema.json` or with `--alter` updates `schema.json`
only. It does not rebuild either FTS index because the indexed columns do not
change. `railui generate resource ... --alter` keeps an existing non-default
weight when the field spec omits `weight=`. Pass `:weight=1` explicitly to
reset a weight to the default `1.0`. Removing `:searchable` from a field also
resets its weight to `1.0` and drops both FTS objects, or rebuilds them when
other searchable fields remain.

## Why two indexes and a fallback

`unicode61` is good for Latin words and prefixes, and it is what railui 1.0
shipped. It treats a continuous CJK span as one token, so `东京塔` can match as
a prefix but `京塔` inside a longer span does not. A user searching Chinese,
Japanese, or Korean text usually expects substring matches.

FTS5's built-in trigram tokenizer solves that without a custom C tokenizer,
extra extension, or a server. A new database gets both indexes from the same
migration and the same triggers keep them in sync. The tradeoff is extra index
size and write work for the trigram table.

Two limits remain by design:

- A trigram needs three characters. One- and two-character CJK terms use the
  substring scan. That is correct, but it reads searchable columns and costs
  more on large tables.
- Databases created with the 1.0 migrations have only the `unicode61` table.
  They still work through the scan fallback without a forced migration. A
  searchable-field alter rebuilds both indexes for that project.

The fallback also keeps scan SQL safe: column names come from the validated
schema and quoted identifiers, and query terms are bound parameters. There is
no fuzzy matching, stemming, synonym list, or per-query weight override.

## Verification

The tests cover weighted BM25 ordering, explicit sort override, CJK trigram
substring search, one- and two-character fallback, quoted CJK input, legacy
databases without the trigram table, update and delete trigger synchronization,
generated migration SQL, and CLI weight parsing. See
[search.rs](../crates/railui-data/tests/search.rs) and
[codegen.rs](../crates/railui-codegen/tests/codegen.rs). The synthetic
performance benchmark in [performance.md](performance.md) measures the normal
Latin search path; it does not measure CJK fallback scan latency or trigram
write cost on real data.

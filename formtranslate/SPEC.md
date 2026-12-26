# formtranslate: memory, terms, exchange and checks

This is the shared behaviour of the translation memory, the term base, the exchange files and the checks. `formtranslate/memory.py`, `terms.py`, `exchange.py` and `checks.py` follow it in Python, and form.md follows it in Go. The cases in `vectors/` are the same rules as data: an implementation is right when it gives every expected answer in them. Storage and indexes are each side's own choice. Text, scores, order and file contents are not.

All positions and lengths count Unicode code points. Texts are Unicode strings. Every rule below is written so that it needs only general categories, simple lower case and NFC.

## 1. Text

**White space** is exactly these code points: U+0009 to U+000D, U+0020, U+0085, U+00A0, U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F, U+3000.

**normalise(text)**: NFC, then every run of white space becomes one U+0020, then white space at both ends is removed.

**Placeholder**: `{` + a decimal number from 1 without leading zeros, ASCII digits, + `}`. `{0}`, `{01}` and `{name}` are ordinary text.

**Character languages**: `zh`, `ja`, `th`, by the first part of the language tag. All other languages are word languages. The mode follows the language of the text, never its script.

**tokens(text, language)**, on the normalised text:

1. Remove every code point of category Cf except U+200C and U+200D.
2. Read from left to right. A placeholder is one token. White space gives no token.
3. In a character language every other code point is one token.
4. In a word language a longest run of code points of category L*, M* or N*, or U+200C or U+200D, is one token. Every other code point is one token. So `don't` is `don`, `'`, `t`.

**lower(token)**: the simple lower case of each code point by itself (U+0130 gives `i`), then U+03C2 gives U+03C3. No whole-string or locale rules. A placeholder stays as it is.

**mask(token)**: each run of code points of category Nd becomes one `0`. A placeholder stays as it is.

## 2. Match score

`score(a, la, b, lb)` of two texts. Work in whole ten-thousandths and divide by 10000 at the end, so that no rounding differs.

| in order, the first that holds | score |
| --- | --- |
| the normalised texts are the same, and both neighbours are too (see below) | 10100 |
| the normalised texts are the same | 10000 |
| the tokens are the same (only spacing or invisible marks differ) | 9900 |
| the tokens are the same after `lower` | 9900 |
| the tokens are the same after `mask` | 9800 |
| the tokens are the same after `lower` and `mask` | 9700 |
| otherwise, `n` the longer token count, `d` the Levenshtein distance over tokens | `floor(10000 * (n - d) / n)`; 0 when `n` is 0 |

The distance is over the tokens as they are, each insertion, deletion and replacement costing 1.

**Neighbours.** The neighbours of a segment are the source texts of the segments before and after it in the document, normalised, the empty text at the start or end of the document. An entry matches in context when the caller gives both neighbours, at least one is not empty, and the entry was stored with the same pair.

**Context key.** Neighbours are kept as a key, not as text: for each, the first 16 lower-case hexadecimal digits of SHA-256 over the normalised text in UTF-8, or sixteen `0` for an empty one, joined by one space, before then after.

## 3. Languages

Tags are compared in lower case with `_` read as `-`. Two tags **fit** when they are the same or one is the beginning of the other at a `-`: `en` fits `en-GB`, `en-GB` does not fit `en-US`. Tags are stored and written in the usual form: language in lower case, a four-letter script with a capital, a two-letter region in capitals.

## 4. Memory

`Memory(path)`, an entry being a source text, a target text, a language pair, its context keys and its meta.

`add(source, target, src, tgt, meta)`

- Empty source or target after normalising: nothing is stored.
- Entries with the same pair, normalised source and normalised target are one entry. Adding again raises `uses` by 1 and keeps the newer `who`, `when` and `document` by `when`, and the texts of the newer.
- `meta` may hold `who`, `when` (`YYYY-MM-DDThh:mm:ssZ`, now when absent), `document`, `note`, and `before` and `after`, the neighbours' source texts.
- A context key belongs to one target: storing it for a new target takes it from the other entries with the same pair and source.

`lookup(text, src, tgt, limit=5, floor=0.7)`, and optionally `before` and `after`

- Entries whose languages both fit, with `score >= floor`. A floor below 0.5 counts as 0.5.
- Order: score, highest first; then `when`, newest first; then source, then target, by code point.
- Each answer is `{"id","source","target","score","meta"}`, `meta` holding `who`, `when`, `document`, `note`, `created`, `creator` and `uses`.
- When more than 2,000 entries differ from the text only in spacing, case or digits, the newest 2,000 are enough. When more than 5,000 other entries could reach the floor, the 5,000 that share the most tokens are enough. Same texts are always all seen.

An index may drop an entry early only when it cannot reach the floor. With floor `f`, a text of `n` tokens can only match one of `m` tokens when `f*n <= m <= n/f`, and when the two share at least `f * max(n, m)` tokens, counted with repeats. Compare them after `lower` and `mask`.

## 5. Terms

`Terms(path)`. A concept has names in any number of languages. `find` answers in pairs, source name and target name.

A name has: `term`; `status`, one of `preferred`, `allowed`, `forbidden`; `case`, `any` or `exact`; `forms`, other forms of the name that count as the name; `note`; `gender`; `pos`. A concept has `definition`, `subject` and `note`.

`add(source, target, src, tgt, ...)` puts the target name in the first concept that already has that source name in that language (same normalised text), otherwise in a new one. Adding a name that is there changes it. The status belongs to the target name.

**Where a name is.** Its tokens, or those of one of its forms, stand one after another among the tokens of the text. With `case` `any` compare after `lower`, with `exact` as they are. A form ending in `*` compares its last token as a beginning: `Schaltfläch*` is in `Schaltflächen`. Inflection is never guessed: it is in `forms` or not known.

`find(text, src, tgt)` gives one answer for each place and target name: `{"source","target","status","case","forms","source_forms","note","definition","subject","start","end","concept"}`. `start` and `end` are positions in the normalised text. A place that lies wholly inside a longer place found is dropped; equal places are all kept. Order: `start`, then `end` the furthest first, then status (preferred, allowed, forbidden), then target by code point.

**CSV.** UTF-8 with or without a mark, `,`, `;` or tab. With a first row naming `source` and `target`, the other known columns are `status`, `case`, `forms` (parted by `|`), `note`, `definition`, `subject`. Without one: source, target, status, note.

**TBX.** Written: `<tbx type="TBX-Basic" style="dca" xmlns="urn:iso:std:iso:30042:ed-2">`, `conceptEntry` > `langSec` > `termSec`. Read: that, the DCT style, and the older `martif` form with `termEntry`, `langSet`, `tig` or `ntig`; names are matched without their namespace.

| here | administrativeStatus |
| --- | --- |
| `preferred` | `preferredTerm-admn-sts` |
| `allowed` | `admittedTerm-admn-sts` |
| `forbidden` | `deprecatedTerm-admn-sts`; `supersededTerm-admn-sts` is read as forbidden too |
| none given | `allowed` |

`case` and `forms` have no category in TBX-Basic. They are written as notes on the name, `case: exact` and `forms: a | b`, and read back from notes that have exactly that beginning.

## 6. XLIFF

A document is

```json
{"src": "en", "tgt": "de", "document": "report.pdf", "segments": [
  {"id": "s1", "source": "Press {1}Save{2}.", "target": "", "state": "new", "origin": null, "score": null, "note": "", "locked": false,
   "codes": {"1": {"kind": "open", "pair": 2, "data": "<b>", "type": "fmt", "subtype": "xlf:b"},
             "2": {"kind": "close", "pair": 1, "data": "</b>"}}}]}
```

**Codes.** `{n}` in a text is an inline code only when `codes` has `n`. Otherwise it is written as the plain text it is, and it must still survive translation. `kind` is `open`, `close` or `empty`. `pair` is the other half's number, absent when the other half is not in the segment. `data` is the original code, `equiv` its plain text; both may be absent.

**Written** (XLIFF 2.1, UTF-8): one `file`, one `unit` with one `segment` for each segment. The segment's `id` is the unit's `id` and must match `[A-Za-z0-9._:-]+` and be unique.

| here | in the file |
| --- | --- |
| `src`, `tgt` | `srcLang`, `trgLang`; `srcDir`, `trgDir` `rtl` for a right to left language |
| `document` | `original` on `file` |
| `new`, `draft` | `state="initial"`; `draft` when there is a target |
| `translated`, `reviewed`, `approved` | `translated`, `reviewed`, `final` |
| no target | no `target` element, `state="initial"` whatever the state was |
| `locked` | `translate="no"` on the unit |
| `note` | one `note` |
| `origin`, `score` | `mda:metaGroup category="formtranslate"`, `meta` of type `origin` and `score` |
| a pair of codes that nests properly | `pc`, otherwise `sc` and `ec`; `id` is the opening number |
| half a pair | `sc` or `ec` with `isolated="yes"` |
| an `empty` code | `ph` |
| `data` | `data` in `originalData` |
| the number of a code | `disp`, `dispStart`, `dispEnd`, as `{n}` |
| a character XML cannot hold | `cp` |

**Read**: 2.0 and later 2.x, and 1.2. Each segment is one segment here. Its id is the unit's id, or `unit:segment` when the unit has several (the segment's own id, or its place from 1), with `file:` before it when the file has several `file` elements. `unit` names the unit and `after` is the text between this segment and the next one in the unit.

Codes are numbered in order of appearance in the source, passing over every number that stands as literal `{n}` in the source or target. When every code of the segment shows a different `{n}` as its `disp`, those numbers are used. A code of the target that carries the same id as one in the source has the same number; other codes of the target are numbered after.

1.2: `g`, `bx` and `ex`, `bpt` and `ept` are pairs, matched by `rid`, else `id`; `x`, `ph` are empty; `it` is half a pair by `pos`. `seg-source` with `mrk mtype="seg"` gives one segment for each, matched in the target by `mid`.

| 1.2 | here |
| --- | --- |
| `approved="yes"`, `final`, `signed-off` | `approved` |
| `translated`, `needs-review-translation`, `needs-review-adaptation`, `needs-review-l10n` | `translated` |
| any other or none, with a target | `draft` |
| no target | `new` |
| `state-qualifier` `leveraged-mt`, `mt-suggestion` | origin `machine` |
| `exact-match`, `fuzzy-match`, `id-match`, `leveraged-tm`, `tm-suggestion`, `leveraged-inherited`, `leveraged-repository` | origin `memory` |
| other, with a target | origin `import` |

`alt-trans`, matches and all other modules are not read.

## 7. TMX 1.4

Written with `srclang` of the entry on each `tu` (`*all*` in the header when there are several), `segtype="sentence"`, `datatype="plaintext"`, dates as `YYYYMMDDThhmmssZ`. Each `{n}` is `<ph x="n">{n}</ph>`.

| here | in the file, on `tu` |
| --- | --- |
| `created`, `creator` | `creationdate`, `creationid` |
| `when`, `who` | `changedate`, `changeid` |
| `uses` | `usagecount` |
| `note` | `note` |
| `document` | `prop type="x-document"` |
| each context key | `prop type="x-context"` |

Read: attributes on the target's `tuv` win over those on `tu`. `bpt`, `ept`, `it`, `ph` and `ut` become placeholders numbered in order in the source; one whose whole content is `{n}` keeps that number when all in the segment do. In the target a code has the number of the source code of the same element name with the same `x`, else the same `i`, else the next one of that name not yet used. `hi` keeps its text. The source is the `tuv` that fits `src` when the caller gives it, otherwise the one that fits `srclang`, otherwise the first; every other language, or the one that fits `tgt`, gives one entry. An import never raises `uses` of an entry that is there: the higher number stays, so importing a file twice changes nothing.

## 8. Reading XML safely

- A `DOCTYPE` with only an outside name is passed over and the name never opened. Any declaration inside it, and any entity other than the five of XML and character references, refuses the file.
- Limits: 64 MB for XLIFF and TBX, 4 GB for TMX, 100 elements deep, 8 MB for one tag or one piece of markup, 100,000 code points for one text, 1,000 codes in one segment.
- A file that is not well formed is refused whole, with the line, before anything is stored.
- A TMX file is read in pieces, never whole.
- A character that XML cannot hold is left out of TMX and TBX, which have no way to write it, and of notes.

## 9. Checks

`run(segments, terms, src, tgt)` gives `{"id","rule","message","values"}`, in segment order and in the order below. `values` holds what the message names, for an interface that writes its own sentence. A locked segment is not checked, nor one whose source is empty.

| rule | reported when |
| --- | --- |
| `empty` | the target is empty after normalising. No other rule is then run |
| `same-as-source` | the normalised texts are the same, the languages do not fit, a letter is left without the placeholders, and no term that covers the whole source has this very text as a target that is not forbidden |
| `placeholder` | the placeholders differ, counted with repeats. `values`: the missing, then the added with `+` before them |
| `number` | the numbers differ, see below. `values`: the missing, then the added with `+` |
| `term-missing` | a source name is found, it has target names that are not forbidden, and none of them is in the target. `values`: the source name, then the target names. Once for each source name |
| `term-forbidden` | a source name is found and a forbidden target name of it is in the target, not wholly inside a longer place of one of its other names. `values`: the forbidden name, then the ones to use |
| `double-space` | two or more of U+0020 and U+00A0 stand together inside the target, and none do in the source |
| `end-punctuation` | the kind of the last mark differs |
| `length` | longer than `max` when the segment has one; otherwise, with a source of 10 or more, less than a third or more than three times the source |

**Numbers.** Take the placeholders out (a space in their place). A run is a run of category Nd, each digit as its ASCII digit. A group is runs joined by one of `.` `,` `'` U+2019 U+00A0 U+2009 U+202F U+066B U+066C, written without the joints. The numbers agree when any of these is the same on both sides: the runs, counted with repeats; the groups, counted with repeats; all digits in order. The `values` name the runs that differ.

**Last mark.** Take the placeholders out, NFKC is not applied. From the end pass over white space, Cf, and categories Pe, Pf, Pi, and `"`, `'`. The kinds are: stop `.` `。` `．` `।` `۔` `｡`; ellipsis `…`, `⋯` or `..` at the end; question `?` `？` `؟`; exclamation `!` `！`; colon `:` `：`; semicolon `;` `；` `؛`; comma `,` `，` `、` `،`; none. In Greek (`el`) `;` is a question. When either language is `th`, a stop and none agree.

**Length** counts the code points of the normalised text without the placeholders; in a comparison, not against `max`, each code point of a `zh` or `ja` text counts 2.

## 10. The cases in `vectors/`

| file | what it holds |
| --- | --- |
| `text.json` | `normalise`, `tokens`, `lower`, `mask`, context keys (null when there is none), fitting languages, written tags |
| `score.json` | two texts of one language and their score, the same both ways round |
| `memory.json` | entries added in order, how many are left, lookups with `[target, score]` in order, and the meta of one |
| `terms.json` | names added, `find` as `[source, target, status, start, end]`, TBX files read or refused |
| `checks.json` | one segment each with the terms of `terms.json`, and `[rule, values]` in order |
| `xliff.json` | documents that come back the same, files read (only the fields named are compared), files refused |
| `tmx.json` | files read into an empty memory, files refused that must leave it empty |

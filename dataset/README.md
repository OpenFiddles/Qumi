# Qumi starter training dataset

A huge-by-her-standards starter dataset for training Qumi, built for
Alyshia (Dec 26 plan). **42,343 unique training lines** across six JSONL
files, plus a plain-text corpus and an expected-reply pairs file.
Regenerate any time: `python3 generate_dataset.py` (deterministic, seed
20261226 — same bytes every run; `data/manifest.json` holds SHA-256s).

## Provenance & licence — read this first

- **No scraping.** Nothing here was copied from a website, another
  dataset, or a book. Every line is either hand-written in
  `generate_dataset.py` (584 English definitions, ~130 facts, templates,
  valence statements) or computed/expanded from those by deterministic
  rules (arithmetic is calculated, plurals/morphology are derived,
  scenarios are template combinations with names/places/activities).
- **Licence: CC0-1.0** for the generated output. Alyshia can train Qumi
  on it, share it, remix it, or charge for a service around it. Per the
  OpenFiddles promise the generator code stays public either way.
- Honest quality label: this is a *starter* curriculum (basic English,
  arithmetic, yes/no valence, simple conversation, elementary facts,
  simple reasoning) — exactly the "huge Y/N + English + math" initial
  data from the plan. It is not a frontier-model corpus and does not
  make Qumi know everything; she compounds personal learning on top.
  Template-expanded lines are labelled by `type` so training can weight
  hand-written lines higher (see `weight`: definitions/facts/identity
  1.5–2.0, template filler 0.4–1.0).

## Files (`data/`)

| File | Lines | What |
|---|---|---|
| `english.jsonl` | 8,870 | definitions, parts of speech, plurals/-ing, spelling, antonyms, prefix/suffix sense, example sentences |
| `math.jsonl` | 15,070 | + − × ÷, squares, parity, comparison, percents, fractions, simple algebra, sequences, geometry, word problems, times tables |
| `yes_no.jsonl` | 7,629 | good/bad valence, true/false facts, kind/unkind scenarios, positive/negative words |
| `conversation.jsonl` | 3,165 | greetings, feelings, likes, polite patterns, identity Q/A (she/her, Alyshia is her mom) |
| `facts.jsonl` | 534 | science, geography, history, language, computing facts + true/false checks |
| `reasoning.jsonl` | 7,075 | animal classes, syllogisms, comparisons, cause/effect, odd-one-out, calendar |
| `corpus.txt` | 42,343 | every line as plain text (Train **option A**: paste/feed huge text) |
| `pairs.txt` | 12,569 pairs | `you:` / `qumi:` expected-reply pairs (Train **option B**) |
| `manifest.json` | — | seed, licence, per-file lines/bytes/SHA-256 |

JSONL row format: `{"type": "...", "input": "...", "output": "...", "weight": 1.0}`.

## How Alyshia trains Qumi with it

**Option A — huge text (simplest):** in the Train tab (app/dashboard),
choose option A and feed `corpus.txt` (or paste it in chunks). From the
CLI, point qq's training at the file, e.g. `qq train --file dataset/data/corpus.txt`
(exact flag spelling lives in `qq/` — check `qq train --help`; the
dashboard's Train section queues text to `train-inbox.txt` for qq).
Train in epochs and respect the RAM rule (≤40% current RAM on Android);
the watchdog checkpoints so a cancelled run resumes.

**Option B — expected-reply pairs:** choose option B and load
`pairs.txt`, or add your own `you:`/`qumi:` pairs. Pairs are training
data she learns from — not scripted lines she parrots forever.

**Yes/no first:** if she is near-blank, start with `yes_no.jsonl` +
`english.jsonl` (valence + words), then math, then the rest. Feedback
(y/n, good/bad) during chat keeps teaching her after the dataset.

**Hugging Face datasets (optional, later):** qq can pull open datasets
from Hugging Face without a token for public ones (token only if you
paste one for gated models — never stored/logged). Before training on
any HF dataset, check its licence card: prefer CC0/CC-BY/Apache-2.0/
MIT, avoid "research only"/non-commercial if a paid service is ever
planned, and never train on scraped personal data. Good starter
families to evaluate: simple-English corpora, grade-school math word
problems, and instruction datasets with permissive licences — verify
the licence on the dataset page at download time, it can change.

## Growing it

Add words to `VOCAB`, facts to `FACTS`, scenarios to the templates in
`generate_dataset.py`, rerun, and the manifest updates. Keep new content
age-appropriate and hand-written or computed — no scraping sites that
forbid it, no copying other datasets without a licence that allows it.

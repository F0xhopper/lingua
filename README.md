# interpres

An adaptive Latin translation tutor for the terminal. It gives you one sentence of the Vulgate New Testament at a time, you translate it, and it works out what you understood, what you did not, and what to show you next.

Built with Rust and [ratatui](https://ratatui.rs). Grading, composing and questions use the Claude API; everything else runs locally from a SQLite database.

## Setup

```sh
cargo install --path .
interpres build-corpus        # once: downloads sources (~35 MB) and builds the sentence database
export ANTHROPIC_API_KEY=...  # optional, see below
interpres
```

Without an API key the tutor still works: you see the reference translation and rate yourself. With a key, your translation is graded, errors are tied to the exact Latin words, and Compose, "tell the tutor" and "ask a question" become available.

Optional `~/.config/interpres/config.toml`:

```toml
model = "claude-opus-5-5"   # any Claude model id
effort = "medium"           # reasoning effort for grading: low, medium, high
session_length = 10
# api_key = "..."           # alternative to the environment variable
```

Data lives in `~/.local/share/interpres` (`corpus.db` is rebuildable, `user.db` is your progress). Set `INTERPRES_DATA` to move it.

## What you can do

| Menu | What it does |
|---|---|
| Practise | Sentences near your level, weighted towards weak skills, your focus list and words due for review |
| Read through a book | Consecutive sentences in order, with a bookmark per book |
| Drill a skill or word | Only sentences containing one construction, form or word, easiest first, after a short explainer |
| Compose | The model writes new practice sentences on a subject you choose, at your level, using your focus skills |
| Review | Sentences you missed, returning after 1, 3, 9 and 27 days |
| Sources | Limit practice and drills to chosen books and chapter ranges |
| Progress | Your level and the state of each skill |

In a session:

- `Tab` moves to the Latin; `←` `→` choose a word, `g` shows its meaning, `p` its parse. Lookups cost a little score and queue the word for review.
- `Ctrl-R` shows the answer (counts as a miss), `Ctrl-S` skips without recording.
- After feedback: `t` try again (not counted), `w` show every word, `a` ask a question about the sentence.
- After a good answer you sometimes get a quick check on one word ("what case is *mari*?"). It is answered from the treebank, not the model, and guards against translating familiar verses from memory.

On the drill screen, `f` and `x` put a skill on your focus or avoid list, and `t` lets you describe what you want in your own words.

## How it works

**Corpus.** `build-corpus` parses the PROIEL treebank of Jerome's Vulgate (about 10,700 usable sentences with hand-checked lemmas, morphology and syntax), aligns the Douay-Rheims by verse as a reference, and attaches short glosses. Rules over the parse trees tag each sentence with the skills it exercises (35 of them: cases, tenses, verb forms, pronouns, and constructions such as the ablative absolute or indirect statement). Each sentence gets a difficulty from its length, vocabulary rarity and constructions, expressed as a percentile.

**Learner model.** Your level is a number from 0 to 100 on the same percentile scale, moved after each counted attempt by how the result compared with expectation. Each skill keeps weighted success and failure evidence that fades over time and shows as untested, weak, shaky or strong. Words you look up or get wrong go into a spaced review list and pull sentences containing them into practice.

**Grading.** One API call per answer with structured output: a score, a result for each skill the sentence exercises, errors with the indices of the Latin words involved, missed vocabulary and short feedback. If the call fails you can rate the attempt yourself, so nothing is lost.

**Composed sentences** are stored separately from the corpus, always labelled as written by the model, and never presented as Scripture. They update skills but not your level.

### Checking the grader

```sh
interpres eval-grader
```

runs `eval/grader_cases.json`: translations with planted errors (a perfect read as a present, an ablative absolute taken as a relative clause) and correct ones in different styles. Run it after changing the grading prompt or the model.

## Layout

```
src/corpus.rs   one-off corpus builder
src/skills.rs   skill taxonomy and detection rules
src/store.rs    database access (corpus + learner data)
src/learner.rs  level, skill evidence, word and sentence review
src/select.rs   choosing the next sentence for each mode
src/ai.rs       Claude API client and prompts
src/app.rs      interface state and behaviour
src/ui.rs       rendering
src/eval.rs     grader regression check
src/tests.rs    end-to-end tests driving the interface
```

## Sources and licences

The data is downloaded at build time and is not part of this repository.

- Latin text and annotation: [PROIEL Treebank](https://github.com/proiel/proiel-treebank), Jerome's Vulgate, CC BY-NC-SA. Non-commercial use only. The text has no punctuation or capitals. The Gospels, Acts, Revelation and the major Pauline letters are complete; Hebrews and the Catholic epistles are only partly annotated.
- English reference: Douay-Rheims, Challoner revision (public domain).
- Glosses: [Collatinus](https://github.com/biblissima/collatinus) lemma list (GPL), with corrections for common words. About 15% of lemmas, mostly rare, have no gloss; with an API key these are looked up on demand and cached.

## Not done yet

- Other sources (Psalms and the Office, classical authors).
- Sending missed words to Anki and a session line to a daily note.
- A comprehension mode (answer a question about the sentence without translating it).

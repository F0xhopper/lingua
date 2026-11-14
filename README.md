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
passage_length = 6         # sentences per reading passage
# api_key = "..."           # alternative to the environment variable
```

Data lives in `~/.local/share/interpres` (`corpus.db` is rebuildable, `user.db` is your progress). Set `INTERPRES_DATA` to move it.

## What you can do

The home screen opens on **Today**: a short plan worked out from what is due, what you have done today and what keeps going wrong. Press Enter to do the next step, and when a session ends, Enter carries on to the one after. You never have to choose unless you want to.

| Today's step | When it appears |
|---|---|
| Review | Sentences you missed are due again |
| Practise | Every day: a session of sentences at your level |
| Drill | A skill you missed at least twice this week, or one marked weak |
| Read on | The next passage of the book you are reading |

Everything is also available from the menu underneath:

| Menu | What it does |
|---|---|
| Practise | Sentences near your level with at most a word or two you do not know, weighted towards weak or rusty skills, your focus list and words due for review |
| Read a book | A passage of consecutive sentences to read for meaning, then a few questions; you translate only the sentences you did not follow. Or go sentence by sentence |
| Drill a skill or word | One construction, a confusable pair mixed together, or a word, easiest first, after a short explainer |
| Compose | The model writes new practice sentences on a subject you choose, at your level, using your focus skills |
| Review | Sentences you missed, returning after 1, 3, 9 and 27 days |
| Sources | Limit practice and drills to chosen books and chapter ranges |
| Progress | Your level, vocabulary coverage and the state of each skill |

In a session:

- `Tab` moves to the Latin; `←` `→` choose a word, `g` shows its meaning, `p` its parse. Lookups cost a little score and queue the word for review.
- `Ctrl-R` shows the answer (counts as a miss), `Ctrl-S` skips without recording.
- After feedback: Enter goes on, `t` try again (not counted), `w` show every word, `a` ask a question about the sentence.
- After a miss you translate the part you got wrong once more before moving on. It is not scored; doing it yourself is what makes the correction stick.
- After a good answer you sometimes get a quick check on one word ("what case is *mari*?"). It is answered from the treebank, not the model, and guards against translating familiar verses from memory.
- In a mixed drill ("Perfect or imperfect?") you first say which of the two the sentence contains, then translate it.
- The session summary names the skill you have missed most this week and offers a drill on it (`d`).

On the drill screen, `f` and `x` put a skill on your focus or avoid list, and `t` lets you describe what you want in your own words.

## How it works

**Corpus.** `build-corpus` parses the PROIEL treebank of Jerome's Vulgate (about 10,700 usable sentences with hand-checked lemmas, morphology and syntax), aligns the Douay-Rheims by verse as a reference, and attaches short glosses. Rules over the parse trees tag each sentence with the skills it exercises (35 of them: cases, tenses, verb forms, pronouns, and constructions such as the ablative absolute or indirect statement). Each sentence gets a difficulty from its length, vocabulary rarity and constructions, expressed as a percentile.

**Learner model.**

- *Level*: a number from 0 to 100 on the same percentile scale as sentence difficulty, moved after each counted attempt by how the result compared with expectation.
- *Skills*: each keeps weighted success and failure evidence and shows as untested, weak, shaky, strong or rusty. A strong skill turns rusty when it has gone unpractised for longer than its evidence supports (10 days plus 4 per piece of evidence), and practice then brings it back for a check.
- *Vocabulary*: a word counts as known if it is a name, is among the commonest words for your level, or you have translated sentences containing it correctly three times. Looking a word up or getting it wrong makes it unknown again and queues it for spaced review. Practice prefers sentences with exactly one unknown word and avoids those with more than two.
- *Repeated errors*: every graded skill result is logged, and the skill missed most often in the last seven days becomes the suggested drill. If the skill it is commonly confused with is slipping too, the mixed drill is suggested.

**Grading.** One API call per answer with structured output: a score, a result for each skill the sentence exercises, errors with the indices of the Latin words involved, missed vocabulary and short feedback. If the call fails you can rate the attempt yourself, so nothing is lost.

**Composed sentences** are stored separately from the corpus, always labelled as written by the model, and never presented as Scripture. They update skills but not your level.

### Checking the grader and the tags

```sh
interpres eval-grader      # 66 translations with planted errors and correct ones in varied styles
interpres check-tags       # audit the skill tags on 200 random sentences
```

`eval-grader` runs `eval/grader_cases.json`. Run it after changing the grading prompt or the model.

`check-tags` asks the model to decide independently, from written criteria, which skills each sampled sentence contains, and compares that with the rules. Disagreements go to `eval/tag_check.tsv` to be read by a person: the model is a second opinion, not the truth, and in practice many of its disagreements are things it overlooked. Three rounds of this found and fixed real gaps in the rules (two-word passives, `ita ... ut` result clauses, subjects under a coordinator), taking agreement from 91% to 96%.

Both commands make API calls: about 66 and 25 requests respectively.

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
- Passage questions for composed sentences and for the sentence-by-sentence mode.

# Lingua

A daily Latin reading tutor built on the Vulgate New Testament. It gives you a sentence or a passage, you translate or read it, and it works out what you understood, what you did not, and what to show you next. Words you look up or miss come back in fresh sentences on a spaced schedule.

The web app (`web/`) is Next.js: it signs in with Supabase Auth, works on a phone or a computer, and keeps your progress in Supabase Postgres. Behind it is a Rust service. Grading, composing and questions use the Claude API; everything else is computed locally from a sentence database.

```
web/ (Next.js)  ──/api──▶  lingua serve (Rust, axum)  ──▶  Supabase Postgres   learner data
      │                          │                    ──▶  corpus.db (SQLite)  10,700 sentences, read-only
      └── Supabase Auth ─────────┘ verifies the sign-in token
```

## Run it locally

You need Rust, Node 20+ and pnpm.

```sh
cargo build
cargo run -- build-corpus          # once: downloads sources (~35 MB) and builds the sentence database
cargo run -- serve --dev           # the API on http://127.0.0.1:8787, no sign-in, local SQLite

cd web
pnpm install
pnpm dev                           # the app on http://localhost:3000
```

`--dev` is for your own machine only: every request is the same local user. Set `ANTHROPIC_API_KEY` before `serve`: every answer is checked by the model, so without it sentences can be read and looked up but not answered.

## Launch it

### 1. Supabase

1. Create a project at supabase.com.
2. Apply the schema: `npx supabase link --project-ref <ref>` then `npx supabase db push`, or paste **every** file in `supabase/migrations/` into the SQL editor, in order (there are two). Every table has row level security with no policies, so the browser key cannot read or change anything; only the API can. The API checks at start that every table exists.
3. Under **Authentication > Sign In / Providers**, enable the providers you want (Google and GitHub are the defaults the login page offers) and email sign-in links. For company single sign-on, add a SAML provider (`npx supabase sso add`) and set `NEXT_PUBLIC_ENTERPRISE_SSO=1`.
4. Under **Authentication > URL Configuration**, set the site URL to your web address and add `https://<your-site>/auth/callback` to the redirect URLs.
5. Keep email confirmation on, and turn off new sign-ups once you have signed in. Set `ALLOWED_EMAILS` on the API (below): it only lets in listed addresses that Supabase has confirmed, and will not start without the list unless `ALLOW_ANYONE=1` is set. The API uses your Anthropic key for anyone it lets in.

### 2. The API

Build the image and run it anywhere that runs containers (Fly.io, Render, Railway, a small VM):

```sh
docker build -t lingua-api .
docker run --env-file .env -p 8080:8080 lingua-api
```

Copy `.env.example` to `.env` and fill it in. The ones that matter:

| Variable | What it is |
|---|---|
| `SUPABASE_URL` | The project URL. Tokens are checked against the keys it publishes. |
| `DATABASE_URL` | The project's Postgres connection string: session pooler (port 5432) or direct. Not the transaction pooler. |
| `ALLOWED_EMAILS` | Comma-separated addresses that may use the service. Required, unless `ALLOW_ANYONE=1`. |
| `DATABASE_CA_CERT` | The project's CA certificate, if your system does not already trust the database's certificate. |
| `AI_DAILY_LIMIT` | Model requests one account may make per day (default 100). Kept in the database, so it survives restarts. |
| `ANTHROPIC_API_KEY` | For grading, questions and composing. Optional. |
| `ALLOWED_ORIGINS` | Only if browsers call the API directly instead of through the web app's proxy. |
| `RESEND_API_KEY`, `REMINDER_FROM`, `REMINDER_SECRET`, `SITE_URL` | Optional: daily reminders by email. See Reminders below. |

The service refuses to start without `SUPABASE_URL` and `DATABASE_URL` unless `--dev` is passed, and checks at start that the tables exist. `GET /api/health` is the health check.

### 3. The web app

Deploy `web/` to Vercel (or anywhere that runs Next.js) with:

| Variable | What it is |
|---|---|
| `NEXT_PUBLIC_SUPABASE_URL` | The project URL. |
| `NEXT_PUBLIC_SUPABASE_PUBLISHABLE_KEY` | The publishable (anon) key. |
| `API_URL` | Where the API runs. Requests to `/api` are proxied there. |
| `NEXT_PUBLIC_SITE_URL` | This site's public address. Redirects after sign-in go here and nowhere else. |
| `NEXT_PUBLIC_AUTH_PROVIDERS` | Sign-in buttons to show, e.g. `google,github`. |
| `NEXT_PUBLIC_API_URL` | Optional: have browsers call the API directly. A hosting platform's proxy may cut off a slow grading request; this avoids it. Then list the site in the API's `ALLOWED_ORIGINS`. |

It can be added to a phone's home screen from the browser's share menu.

### 4. Automatic deploys

Pushing to `main` releases everything:

| Part | How it is released |
|---|---|
| Web app | Vercel builds and deploys it through its GitHub integration (root directory `web`). Pull requests get preview deployments. |
| Database | `.github/workflows/deploy.yml` runs `supabase db push`, which applies any new files in `supabase/migrations/`. |
| API | The same workflow then runs `flyctl deploy` and checks the health endpoint answers. |

The workflow runs the tests first (`ci.yml`), applies migrations before releasing the API (which checks at start that every table exists), and only redeploys the parts whose files changed. It needs three repository secrets (`FLY_API_TOKEN`, `SUPABASE_ACCESS_TOKEN`, `SUPABASE_DB_PASSWORD`) and two variables (`SUPABASE_PROJECT_REF`, and `DEPLOY_ENABLED=true` once the secrets are in place; until then it only runs the tests).

The Fly.io app is defined in `fly.toml`: one small machine in London that stops when idle. Its secrets (`DATABASE_URL`, `ANTHROPIC_API_KEY`, `ALLOWED_EMAILS`, `SUPABASE_URL`, `ALLOWED_ORIGINS`) are set with `fly secrets set`. The hosted web app calls the API directly (`NEXT_PUBLIC_API_URL`), so a slow grading request is not cut off by a proxy.

## What you can do

**Today** opens on a short plan with reading at its centre: a couple of passages from the book you are in, then whatever is due for review, a short translation check, and a drill if something keeps going wrong. One button does the next step, starting with the reading.

| Menu | What it does |
|---|---|
| Read | The main activity. A passage of consecutive sentences to read for meaning, with every word closed until you look it up (free, and it goes into review), then one question on the passage as a whole, answered by choosing from four, and one on a detail, answered in your own words (the detail is dropped while you keep answering correctly). A sentence whose question you got wrong is translated once, with its English and the answer kept back until you have: two sentences at most, with no corrections or quick checks after them. A partly right answer is simply told what was meant. You finish by reading the whole passage once more with the English under each sentence. The books are laid out as a path from the easiest (John) to the hardest, with how each sits against your level; the app recommends the next one and moves you on when a book is finished, and you can read any book at any time. Passages come back to be read again after about 3 and 10 days. **No questions** reads a book on, one passage after another, with nothing to answer |
| Practise | Everything that supports the reading, each with a line saying what it is. **Translate**: a few sentences at your level, mostly from the book you are in. **Review**: sentences you missed and a fresh sentence for every word that is due, with the number due shown beside Practise. **Drill**: one construction, or a confusable pair mixed together, easiest first, after a short explainer; also an eight-question forms warm-up. **Write Latin**: a short English sentence to put into Latin, graded for any correct Latin (or compared with the Vulgate when there is no model). **Sentences written for you**: the model writes new practice sentences on a subject you choose. Focus and avoid lists sit at the bottom, apart from the things that start a session |
| Words | Every word you looked up, marked or got wrong, with when it is next due; drill any word |
| Grammar | A reference: tables of forms (nouns, adjectives, pronouns, sum and the four conjugations), and every construction the tutor tracks, each with its explanation and an example from the text that can be drilled |
| Progress | Level, the last twelve weeks, chapters and books read, the next milestones, and the state of each skill |
| Tutor | A Latin specialist you can ask from any screen. It sees the sentence you are on and your record, answers from numbered treebank passages you can open, and gives only hints while you are still translating |
| Settings | Typed or quick answers, explanations of new constructions, session length, how the Latin is set (typeface, size, punctuation, long vowels on dictionary forms, reading aloud), a daily reminder, sources (books and chapters), the placement check, erase progress |

Any step of today's plan can be started from its row, and a message that tells you to go somewhere has a button that goes there.

In a sentence:

- Tap a word and **Look up** shows its meaning and its form together. It costs a little score and stores the word for review. **Not sure** stores it with no cost and without showing it.
- What is set is a whole thought. The treebank cuts verses very small, so a sentence too slight to translate by itself is set together with its neighbours in the same verse: three words that give the reason for what was just said (*quadriduanus enim est*) come with what was said (*Domine, iam fetet*), and words that only say who is speaking (*dicit ei Martha*) come with the speech. Practice passes over anything that still ends by introducing a speech, or is cut off at its conjunction, or has fewer than four words.
- The sentence is shown where it stands on the page: the rest of its verse, or else the sentence before, runs on with it in grey as one paragraph, and the part to translate is in dark ink. The grey words open freely, at no cost and with nothing stored.
- No meanings are shown until you ask. Looking up a word you have never met costs nothing; either way it is stored to come back in a later sentence. A word met only once or twice in the whole New Testament is never stored: it is not worth a place in review.
- The first time a sentence brings a construction you have not met, a short explanation comes before it (at most two in a session, each construction once; it can be turned off in Settings).
- Every answer is checked by the model, with errors tied to the exact Latin words. If the model cannot be reached nothing is recorded, and the answer stays in the box to be sent again. (Only the two-minute placement check is read and self-rated.)
- After a miss you translate the part you got wrong once more before moving on.
- After a good answer you sometimes get a quick check on one word ("what case is *mari*?"), answered from the treebank, not the model.
- A session left half-way can be picked up on another device.

## How it works

**Corpus.** `build-corpus` parses the PROIEL treebank of Jerome's Vulgate (about 10,700 usable sentences with hand-checked lemmas, morphology and syntax), aligns the Douay-Rheims by verse as a reference, and attaches short glosses. Rules over the parse trees tag each sentence with the skills it exercises (35 of them). Each sentence gets a difficulty from its length, vocabulary rarity and constructions, expressed as a percentile.

**Learner model.**

- *Level*: a number from 0 to 100 on the same percentile scale as sentence difficulty, moved after each counted attempt by how the result compared with expectation.
- *Reading first*: the daily plan is a set number of passages (two by default) and a short translation check (five sentences by default); both are settings. A beginner's passages are four sentences long. Without the model there are no questions to answer, so after you mark what you followed one of those sentences is picked for you to translate as a check.
- *Starting point*: everyone starts at the bottom of A1 with the shortest, commonest sentences, and nobody has to choose a level. A new learner is asked once whether they have Latin already: they can pick one of four starting points, or take a placement check of six sentences that get harder or easier according to how each was read, which sets the level and records nothing else. The check can be taken again from Settings. The level moves quickly for the first thirty sentences. "Start again from A1" returns to the bottom and keeps the history.
- *One new thing at a time*: practice prefers a sentence with at most one word the learner does not know and at most one construction they have not been tested on. A learner who starts higher up is taken to have met the easier constructions, as they are taken to know the commoner words.
- *Questions thin out*: a passage's questions cover three sentences in four at first, a half once three in four of the recent ones were answered correctly (over at least three passages), and a third once nine in ten were. Wrong answers bring the share back up. Reading on with no questions does not count either way.
- *Reading level*: a CEFR-style band (Pre-A1 to B2) for reading the Vulgate New Testament. It is the one scale the learner is shown; the 0 to 100 number behind it appears only on the Progress page. A band is reached only when the level, the share of running vocabulary known, and the grammar that band depends on all support it; the Progress page lists what is missing for the next one. CEFR is not officially defined for Latin, and this text cannot show more than B2.
- *Skills*: each keeps weighted success and failure evidence and shows as untested, weak, shaky, strong or rusty, with a cautious 0 to 100 score that fades when a skill goes unpractised. A graded answer credits or blames each skill by name. A self-rated miss is shared among the sentence's skills by how likely each was the cause (weaker and harder ones take more), and half of it goes to vocabulary when unknown words were involved. Self-rating also moves the level less than a graded answer.
- *Vocabulary*: a word counts as known if it is a name, is among the commonest words for your level, or you have translated sentences containing it correctly three times. Looking a word up, marking it or getting it wrong makes it unknown again and puts it on the review schedule.
- *Review schedule*: words and sentences are scheduled with FSRS (the algorithm Anki uses, via the `rs-fsrs` crate, default parameters). A due word is guaranteed a sentence: review picks one that contains it, is otherwise readable and has not been seen lately.
- *Repeated errors*: the skill missed most often in the last seven days becomes the suggested drill.

**Punctuation, long vowels and reading aloud.** The treebank has no punctuation. When a sentence is loaded, marks are worked out from its syntax (`src/punct.rs`): commas round a person addressed and round adverbial and relative clauses, a question mark after a question with a question word, a colon after a verb of saying with nothing said yet, otherwise a full stop. A yes-or-no question with no question word keeps its full stop. The text itself is never changed, and the marks can be turned off. Dictionary forms carry long-vowel marks from the Collatinus word list, choosing between homonyms by part of speech; the running text is not marked, and a few of the list's own marks are debatable. Reading aloud uses the device's speech synthesis with an Italian voice, which gives the ecclesiastical pronunciation.

**Reminders.** A learner can ask for an email at an hour of their choosing. `POST /api/reminders/run`, called hourly by `.github/workflows/reminders.yml` with a shared secret, sends one to each learner whose hour it is, who has not opened the app that day and still has something on the plan. Mail goes through Resend (`RESEND_API_KEY`, `REMINDER_FROM`, `REMINDER_SECRET`, `SITE_URL`); without those the setting says so, and a calendar file with a daily event is offered instead. The address is always the one signed in with.

**Grading.** One API call per answer with structured output: a score, a result for each skill the sentence exercises, errors with the indices of the Latin words involved, missed vocabulary and short feedback. If the call fails you can rate the attempt yourself, so nothing is lost.

**The tutor.** Before each question the server gathers evidence: the sentence or passage on screen, example sentences from the corpus for any Latin word or construction the question names, the matching explainer, and the learner's level, weak skills and recently missed words. The model is told to cite passages as `[n]`; afterwards only passages that exist and were cited are kept, and each can be opened under the answer. The translation of a sentence still being worked on is never sent to the browser. It uses a faster model than the grader (`LINGUA_TUTOR_MODEL`, default `claude-sonnet-5-5`).

**The web service.** Each request loads the learner's saved session, applies one action and saves it again. Answers (the reference, glosses, parses, the right option in a quick check) stay on the server until they are earned. Work for the model runs without holding the learner's lock, and a reply that arrives after the learner has cancelled or moved on is discarded. Each account has a daily allowance of model requests (`AI_DAILY_LIMIT`).

## Tests

```sh
cargo test                                   # core, API and sign-in; fails if the corpus has not been built
TEST_DATABASE_URL=postgres://... cargo test web_tests   # the same web tests against Postgres
cd web && pnpm test && pnpm lint && pnpm typecheck
cd web && pnpm e2e                           # a real browser, desktop and phone sizes
npx supabase start && cd web && pnpm e2e:auth   # sign-in by emailed link against a local Supabase (needs Docker)
```

The Postgres run applies the migration to the database it is given, so point it at a throwaway one: `docker run -d -e POSTGRES_PASSWORD=test -p 54329:5432 postgres:17`.

Checks that call the model (and cost money): `lingua eval-grader` runs 66 translations with planted errors through the grader, and `lingua check-tags` audits the skill tags on a sample of sentences. Run `eval-grader` after changing the grading prompt or the model.

## Layout

```
src/corpus.rs   one-off corpus builder
src/skills.rs   skill taxonomy and detection rules
src/db.rs       one query interface over SQLite and Postgres
src/store.rs    data access (corpus + learner data)
src/learner.rs  level, skill evidence, FSRS review of words and sentences
src/select.rs   choosing the next sentence for each mode
src/ai.rs       Claude API client and prompts
src/engine.rs   the tutor as a state machine, for the web service
src/server.rs   HTTP API, sign-in, per-learner locking
web/            the Next.js app
supabase/       database schema and local Supabase config
```

## Sources and licences

The data is downloaded at build time and is not part of this repository.

- Latin text and annotation: [PROIEL Treebank](https://github.com/proiel/proiel-treebank), Jerome's Vulgate, CC BY-NC-SA. **Non-commercial use only**, which applies to any service you run with it. The text has no punctuation or capitals. The Gospels, Acts, Revelation and the major Pauline letters are complete; Hebrews and the Catholic epistles are only partly annotated.
- English reference: Douay-Rheims, Challoner revision (public domain).
- Glosses: [Collatinus](https://github.com/biblissima/collatinus) lemma list (GPL), with corrections for common words. About 15% of lemmas, mostly rare, have no gloss; with an API key these are looked up on demand and cached.

## Known limits

- Nothing has been run against the real model through the web app: grading, passage questions and the tutor are tested with canned replies. Do one live run of each before inviting anyone.
- There is no monitoring or alerting. The API logs each request, refused sign-ins and failed model jobs to standard error; your host keeps those logs. Supabase takes database backups according to your plan.

## Not done yet

- Other sources (Psalms and the Office, classical authors).
- A monthly benchmark on held-out sentences.
- Reminders, and practising offline.

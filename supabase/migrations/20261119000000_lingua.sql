-- Lingua: a learner's progress. Apply with `supabase db push`, or paste into the SQL editor.
--
-- The Rust API is the only reader and writer. It connects with the database password and
-- filters every query by user id. Row level security is enabled on every table with no
-- policies at all, so the publishable key used in the browser cannot read or change
-- anything here, not even the signed-in learner's own rows (which include the answers to
-- the sentence they are working on).
-- Times are Unix seconds.

create table if not exists public.prefs (
  user_id uuid not null references auth.users (id) on delete cascade,
  key text not null,
  value text,
  primary key (user_id, key)
);

create table if not exists public.attempts (
  id bigint generated always as identity primary key,
  user_id uuid not null references auth.users (id) on delete cascade,
  ts bigint not null,
  source text,
  sentence_id bigint,
  mode text,
  answer text,
  score double precision,
  counted bigint,
  hints bigint,
  detail text,
  tag text
);
create index if not exists attempts_user_ts on public.attempts (user_id, ts);
create index if not exists attempts_user_id on public.attempts (user_id, id desc);

create table if not exists public.skill_state (
  user_id uuid not null references auth.users (id) on delete cascade,
  skill text not null,
  ok double precision,
  bad double precision,
  last_ts bigint,
  primary key (user_id, skill)
);

create table if not exists public.skill_events (
  id bigint generated always as identity primary key,
  user_id uuid not null references auth.users (id) on delete cascade,
  ts bigint not null,
  skill text,
  credit double precision
);
create index if not exists skill_events_user_ts on public.skill_events (user_id, ts);

-- Words the learner looked up, marked or got wrong, on an FSRS review schedule.
create table if not exists public.lemma_state (
  user_id uuid not null references auth.users (id) on delete cascade,
  lemma text not null,
  due bigint,
  ivl bigint,
  lapses bigint,
  reps bigint,
  state bigint,
  stability double precision,
  difficulty double precision,
  last_ts bigint,
  primary key (user_id, lemma)
);
create index if not exists lemma_state_due on public.lemma_state (user_id, due);

-- Sentences to translate again, on the same kind of schedule.
create table if not exists public.review (
  user_id uuid not null references auth.users (id) on delete cascade,
  source text not null,
  sentence_id bigint not null,
  due bigint,
  ivl bigint,
  lapses bigint,
  reps bigint,
  state bigint,
  stability double precision,
  difficulty double precision,
  last_ts bigint,
  primary key (user_id, source, sentence_id)
);
create index if not exists review_due on public.review (user_id, due);

-- Practice sentences written by the model. Never Scripture.
create table if not exists public.generated (
  id bigint generated always as identity primary key,
  user_id uuid not null references auth.users (id) on delete cascade,
  ts bigint,
  topic text,
  text text,
  translation text,
  note text,
  skills text,
  tokens text,
  difficulty double precision
);
create index if not exists generated_user on public.generated (user_id);

create table if not exists public.bookmarks (
  user_id uuid not null references auth.users (id) on delete cascade,
  book_id bigint not null,
  sentence_id bigint,
  primary key (user_id, book_id)
);

create table if not exists public.probes (
  id bigint generated always as identity primary key,
  user_id uuid not null references auth.users (id) on delete cascade,
  ts bigint,
  skill text,
  correct bigint
);
create index if not exists probes_user_ts on public.probes (user_id, ts);

create table if not exists public.vocab (
  user_id uuid not null references auth.users (id) on delete cascade,
  lemma text not null,
  seen bigint,
  ok double precision,
  last_ts bigint,
  primary key (user_id, lemma)
);

-- Passages to read a second and third time.
create table if not exists public.rereads (
  user_id uuid not null references auth.users (id) on delete cascade,
  book_id bigint not null,
  first_id bigint not null,
  last_id bigint,
  due bigint,
  stage bigint,
  primary key (user_id, book_id, first_id)
);

-- The session in progress, so it can be picked up on another device.
create table if not exists public.sessions (
  user_id uuid primary key references auth.users (id) on delete cascade,
  state text,
  updated bigint
);

-- Dictionary glosses fetched from the model, shared by every learner.
create table if not exists public.gloss_cache (
  lemma text primary key,
  gloss text
);

do $$
declare t text;
begin
  foreach t in array array['prefs','attempts','skill_state','skill_events','lemma_state','review','generated','bookmarks','probes','vocab','rereads','sessions','gloss_cache']
  loop
    execute format('alter table public.%I enable row level security', t);
    execute format('drop policy if exists "learners see their own rows" on public.%I', t);
  end loop;
end $$;
drop policy if exists "glosses are readable when signed in" on public.gloss_cache;

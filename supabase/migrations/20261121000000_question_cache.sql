-- Comprehension questions written by the model for a passage, shared by every learner who
-- reads it: the first reader waits for them, the rest do not. Keyed by the passage's text.

create table if not exists public.question_cache (
  key text primary key,
  questions text
);

alter table public.question_cache enable row level security;

-- A record of what the tutor was asked and answered, and whether the learner found it
-- helpful: the material for reviewing and improving its answers.

create table if not exists public.tutor_log (
  id bigint generated always as identity primary key,
  user_id uuid not null references auth.users (id) on delete cascade,
  ts bigint not null,
  question text,
  answer text,
  cited bigint,
  helpful bigint
);
create index if not exists tutor_log_user_ts on public.tutor_log (user_id, ts);

alter table public.tutor_log enable row level security;
drop policy if exists "learners see their own rows" on public.tutor_log;

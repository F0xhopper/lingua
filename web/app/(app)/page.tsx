"use client";

import { useRouter } from "next/navigation";
import { useEffect, useMemo, useState } from "react";
import { ArrowRight, BookOpen, Check, Dumbbell, PenLine, Repeat2 } from "lucide-react";
import { Heatmap } from "@/components/heatmap";
import Link from "next/link";
import { Card, ErrorNote, Meter, Ring, Skeleton } from "@/components/ui";
import { toNext } from "@/lib/format";
import { api, ApiError } from "@/lib/api";
import { useHydrated } from "@/lib/hooks";
import { greeting } from "@/lib/roman";
import { stepTone, TONE, toneVars } from "@/lib/tones";
import { useResource, useTutor } from "@/lib/tutor";
import type { Action, SettingsView, StepView, TodayView } from "@/lib/types";

const STEP_ICON = { review: Repeat2, practise: PenLine, drill: Dumbbell, read: BookOpen, reread: BookOpen } as const;

export default function TodayPage() {
  const router = useRouter();
  const { act, busy, view, say } = useTutor();
  const { data, error, reload } = useResource<TodayView>("/today");
  const hydrated = useHydrated();
  const now = useMemo(() => (hydrated ? new Date() : null), [hydrated]);
  const [placing, setPlacing] = useState(false);
  // Coming back from a session, the plan has moved on.
  const marker = `${Boolean(view?.session)}:${Boolean(view?.passage)}`;
  useEffect(() => {
    void reload();
  }, [marker, reload]);

  const start = async (action: Action) => {
    const v = await act(action);
    if (v?.session || v?.passage) router.push("/session");
    else void reload();
  };

  if (error) return <div className="page"><ErrorNote message={error} retry={reload} /></div>;
  if (!data) return <div className="page"><Skeleton kind="today" /></div>;

  const working = busy !== null;
  const next: StepView | undefined = data.plan.find((s) => !s.done);
  const resuming = data.active !== null;
  const go = () => (resuming ? router.push("/session") : start({ type: "step" }));

  // Where to begin: one of the fixed starting points, or the very beginning.
  const place = async (level: number | null) => {
    setPlacing(true);
    try {
      await api<SettingsView>("/settings", level === null ? { welcomed: true } : { level });
      await reload();
      if (level !== null) say("Your starting point is set. It moves quickly from here as you read.");
    } catch (e) {
      say(e instanceof ApiError ? e.message : "Could not save that.");
    } finally {
      setPlacing(false);
    }
  };

  return (
    <div className="page rise">
      <header className="mb-6">
        <h1 className="title" suppressHydrationWarning>
          <span lang="la">{now ? greeting(now) : "Salve"}</span>
        </h1>
        <p className="subtitle mt-1.5">
          {data.all_done ? "You have done everything for today." : data.today_count === 0 ? "Read a little Latin every day. The rest supports the reading." : "Reading first, then a short check on accuracy."}
        </p>
      </header>

      {/* Asked once, of someone who has done nothing yet. The plan below works without an answer. */}
      {data.welcome && (
        <Card left="Have you read Latin before?" right="Asked once" className="mb-4">
          <div className="card-body">
            <p className="max-w-[60ch] text-[13.5px] text-muted">
              Lingua starts everyone with the shortest, commonest sentences and gets harder as you do. If you already have some Latin, say where to begin, or let eight quick sentences decide.
            </p>
            <div className="mt-4 grid gap-2 sm:grid-cols-2">
              {data.placements.map((p, i) => (
                <button key={p.level} className="inset px-4 py-3 text-left transition-colors hover:bg-raised" onClick={() => place(i === 0 ? null : p.level)} disabled={placing || working}>
                  <span className="block font-semibold">{p.title}</span>
                  <span className="block text-[12.5px] text-muted">{p.detail}</span>
                </button>
              ))}
            </div>
            <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
              <span className="text-[12.5px] text-faint">Whatever you choose, your level keeps adjusting to how you read.</span>
              <button className="btn btn-sm" onClick={() => start({ type: "placement" })} disabled={placing || working}>
                Not sure: take the two-minute check <ArrowRight size={14} />
              </button>
            </div>
          </div>
        </Card>
      )}

      {/* The one thing to do next. */}
      <section className="card flex flex-wrap items-center gap-5 p-6" style={toneVars(next ? stepTone(next.kind) : TONE.practise)}>
        <Ring share={data.plan.length ? data.steps_done / data.plan.length : 0} size={84}>
          <span className="num block text-[22px] font-bold leading-none">
            {data.steps_done}/{data.plan.length}
          </span>
        </Ring>
        <div className="min-w-[12rem] flex-1">
          <div className="label">{resuming ? "In progress" : data.all_done ? "All done" : "Next up"}</div>
          <div className="mt-0.5 text-[20px] font-bold leading-snug tracking-tight">
            {resuming ? data.active!.label : data.all_done ? "Today’s plan is finished" : next!.title}
          </div>
          <div className="mt-0.5 text-[13.5px] text-muted">
            {resuming
              ? data.active!.kind === "session"
                ? `${data.active!.done} of ${data.active!.target} done`
                : "Pick up where you left off"
              : data.all_done
                ? "Anything more is a bonus. Reading on, with no questions, is the best use of it."
                : next!.reason}
          </div>
        </div>
        {data.all_done && !resuming ? (
          <span className="flex w-full flex-wrap gap-2 sm:w-auto">
            <button className="btn btn-primary btn-lg flex-1 sm:flex-none" onClick={() => start({ type: "read_on", book_id: null })} disabled={working}>
              Keep reading <ArrowRight size={18} />
            </button>
            <button className="btn btn-lg flex-1 sm:flex-none" onClick={() => start({ type: "practise" })} disabled={working}>
              Translate more
            </button>
          </span>
        ) : (
          <button className="btn btn-primary btn-lg w-full sm:w-auto" onClick={go} disabled={working}>
            {resuming ? "Resume" : data.today_count === 0 ? "Begin" : "Continue"} <ArrowRight size={18} />
          </button>
        )}
      </section>

      {/* Today's steps, each in the colour of its part of the app. Any of them can be started from here. */}
      <Card left="Today’s plan" right={`${data.steps_done} of ${data.plan.length} done`} className="mt-4">
        <ol className="p-3">
          {data.plan.map((s, i) => {
            const Icon = STEP_ICON[s.kind];
            return (
              <li key={i} aria-current={s === next ? "step" : undefined} style={toneVars(stepTone(s.kind))}>
                <button
                  className="plan-step flex w-full items-center gap-3.5 rounded-2xl px-3 py-2.5 text-left"
                  onClick={() => start({ type: "step", index: i })}
                  disabled={working}
                  aria-label={`${s.done ? "Do again" : "Start"}: ${s.title}`}
                >
                  <span className={`tile ${s.done ? "pop" : ""}`} style={s.done ? { background: "var(--raised)", color: "var(--muted)" } : undefined}>
                    {s.done ? <Check size={17} strokeWidth={2.6} /> : <Icon size={16} strokeWidth={1.7} />}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className={`block font-bold ${s.done ? "text-muted" : ""}`}>{s.title}</span>
                    <span className="block text-[12.5px] text-muted">{s.reason}</span>
                  </span>
                  <span className="plan-go flex-none text-[12.5px] font-semibold text-muted">
                    {s.done ? "Again" : "Start"} <ArrowRight size={13} className="inline" />
                  </span>
                </button>
              </li>
            );
          })}
        </ol>
      </Card>

      <div className="mt-4 grid grid-cols-2 gap-4 sm:grid-cols-4">
        {[
          {
            label: "Words read",
            value: data.words_today.toLocaleString(),
            note: data.words_total === 0 ? "of Latin, today" : `today · ${data.words_total.toLocaleString()} in all`,
          },
          {
            label: "Streak",
            value: data.streak,
            note: `${data.streak === 1 ? "day" : "days"}${data.spare > 0 ? ` · ${data.spare === 1 ? "a day" : `${data.spare} days`} off in hand` : ""}`,
          },
        ].map((s) => (
          <div key={s.label} className="card px-5 py-4">
            <div className="label">{s.label}</div>
            <div className="num mt-1 text-[28px] font-bold leading-none">{s.value}</div>
            <div className="mt-1 truncate text-[12.5px] text-muted">{s.note}</div>
          </div>
        ))}
        {/* The level: one band and how far through it. What is behind it is on Progress. */}
        <Link href="/progress" className="card px-5 py-4 transition-colors hover:border-line-strong" aria-label={`Level: ${data.cefr.band}, ${data.cefr.name}, ${toNext(data.cefr)}`}>
          <div className="label">Level</div>
          <div className="mt-1 flex items-baseline gap-1.5">
            <span className="text-[28px] font-bold leading-none">{data.cefr.step}</span>
            <span className="truncate text-[12.5px] text-muted">{data.cefr.name}</span>
          </div>
          <div className="mt-2">
            <Meter value={data.cefr.next ? data.cefr.progress : 1} />
          </div>
        </Link>
        {/* What is due can be reviewed straight from its number. */}
        <button
          className="card px-5 py-4 text-left transition-colors enabled:hover:border-line-strong"
          style={toneVars(TONE.review)}
          onClick={() => start({ type: "review" })}
          disabled={working || data.due === 0}
          aria-label={data.due === 0 ? "Nothing is due for review" : `Review the ${data.due} that are due`}
        >
          <div className="label">Due</div>
          <div className="num mt-1 text-[28px] font-bold leading-none">{data.due}</div>
          <div className="mt-1 truncate text-[12.5px] text-muted">
            {data.due === 0 ? "nothing waiting" : (
              <>
                review now <ArrowRight size={12} className="inline" />
              </>
            )}
          </div>
        </button>
      </div>

      <Card left="Activity" className="mt-4">
        <div className="card-body overflow-hidden">
          <Heatmap activity={data.activity} today={data.today} total={data.year_total} />
        </div>
      </Card>
    </div>
  );
}

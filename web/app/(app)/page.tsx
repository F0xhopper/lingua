"use client";

import { useRouter } from "next/navigation";
import { useEffect, useMemo, type CSSProperties } from "react";
import { ArrowRight, BookOpen, Check, Dumbbell, PenLine, Repeat2 } from "lucide-react";
import { Heatmap } from "@/components/heatmap";
import { Card, ErrorNote, Ring, Skeleton } from "@/components/ui";
import { useHydrated } from "@/lib/hooks";
import { greeting } from "@/lib/roman";
import { stepTone } from "@/lib/tones";
import { useResource, useTutor } from "@/lib/tutor";
import type { Action, StepView, TodayView } from "@/lib/types";

const STEP_ICON = { review: Repeat2, practise: PenLine, drill: Dumbbell, read: BookOpen, reread: BookOpen } as const;

export default function TodayPage() {
  const router = useRouter();
  const { act, busy, view } = useTutor();
  const { data, error, reload } = useResource<TodayView>("/today");
  const hydrated = useHydrated();
  const now = useMemo(() => (hydrated ? new Date() : null), [hydrated]);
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

      {/* The one thing to do next. */}
      <section className="card flex flex-wrap items-center gap-5 p-6" style={{ "--tone": next ? stepTone(next.kind) : "var(--primary)" } as CSSProperties}>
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
                ? "Anything more is a bonus."
                : next!.reason}
          </div>
        </div>
        {data.all_done && !resuming ? (
          <button className="btn btn-lg" onClick={() => start({ type: "practise" })} disabled={working}>
            Practise more
          </button>
        ) : (
          <button className="btn btn-primary btn-lg w-full sm:w-auto" onClick={go} disabled={working}>
            {resuming ? "Resume" : data.today_count === 0 ? "Begin" : "Continue"} <ArrowRight size={18} />
          </button>
        )}
      </section>

      {/* Today's steps, each in the colour of its part of the app. */}
      <Card left="Today’s plan" right={`${data.steps_done} of ${data.plan.length} done`} className="mt-4">
        <ol className="p-3">
          {data.plan.map((s, i) => {
            const Icon = STEP_ICON[s.kind];
            return (
              <li key={i} className="flex items-center gap-3.5 rounded-2xl px-3 py-2.5" aria-current={s === next ? "step" : undefined} style={{ "--tone": stepTone(s.kind) } as CSSProperties}>
                <span className={`tile ${s.done ? "pop" : ""}`} style={s.done ? { background: "var(--raised)", color: "var(--muted)" } : undefined}>
                  {s.done ? <Check size={17} strokeWidth={2.6} /> : <Icon size={16} strokeWidth={1.7} />}
                </span>
                <span className="min-w-0 flex-1">
                  <span className={`block font-bold ${s.done ? "text-muted" : ""}`}>{s.title}</span>
                  <span className="block text-[12.5px] text-muted">{s.reason}</span>
                </span>
              </li>
            );
          })}
        </ol>
      </Card>

      <div className="mt-4 grid grid-cols-3 gap-4">
        {[
          { label: "Streak", value: data.streak, note: data.streak === 1 ? "day" : "days" },
          { label: "Level", value: data.cefr.band, note: data.cefr.provisional ? `${data.cefr.name}, provisional` : data.cefr.name },
          { label: "Due", value: data.due, note: data.due === 0 ? "nothing waiting" : "to review" },
        ].map((s) => (
          <div key={s.label} className="card px-5 py-4">
            <div className="label">{s.label}</div>
            <div className="num mt-1 text-[28px] font-bold leading-none">{s.value}</div>
            <div className="mt-1 truncate text-[12.5px] text-muted">{s.note}</div>
          </div>
        ))}
      </div>

      <Card left="Activity" className="mt-4">
        <div className="card-body overflow-hidden">
          <Heatmap activity={data.activity} today={data.today} total={data.year_total} />
        </div>
      </Card>
    </div>
  );
}

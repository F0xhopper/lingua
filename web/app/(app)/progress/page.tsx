"use client";

import { useRouter } from "next/navigation";

import { Check } from "lucide-react";
import { Trend, WeekBars } from "@/components/charts";
import { StatusMark } from "@/components/ornaments";
import { Card, CountUp, ErrorNote, Meter, PageHeader, Skeleton, Stat } from "@/components/ui";
import { percent, plural } from "@/lib/format";
import { useResource, useTutor } from "@/lib/tutor";
import type { Milestone, ProgressView, Status } from "@/lib/types";

const KIND: Record<Milestone["kind"], string> = { passages: "Reading", chapters: "Chapters", books: "Books", sentences: "Translating", words: "Words", streak: "Days in a row", level: "Level" };

const ORDER: Status[] = ["strong", "shaky", "weak", "rusty", "untested"];
const MEANING: Record<Status, string> = {
  strong: "reliably right",
  shaky: "right more often than not",
  weak: "often missed",
  rusty: "was strong, not practised lately",
  untested: "not enough evidence yet",
};
const BANDS = ["Pre-A1", "A1", "A2", "B1", "B2"] as const;

export default function ProgressPage() {
  const router = useRouter();
  const { act, busy } = useTutor();
  const { data, error, reload } = useResource<ProgressView>("/progress");
  if (error) return <div className="page"><ErrorNote message={error} retry={reload} /></div>;
  if (!data) return <div className="page page-wide"><div className="skeleton mb-6 h-8 w-40" aria-hidden /><Skeleton kind="progress" rows={5} /></div>;
  const groups = [...new Set(data.skills.map((s) => s.group))];
  const w = data.week;
  // The skills most worth working on: lowest score first, among those with a record.
  const ranked = data.skills
    .filter((s) => s.mastery !== null && s.status !== "strong")
    .sort((a, b) => a.mastery! - b.mastery!)
    .slice(0, 5);
  // For each kind of milestone: the next one to reach, and the last one reached.
  const kinds = [...new Set(data.milestones.map((m) => m.kind))];
  const upcoming = kinds.map((k) => data.milestones.find((m) => m.kind === k && !m.done)).filter((m): m is Milestone => Boolean(m));
  const reached = data.milestones.filter((m) => m.done);
  const r = data.reading;
  const drill = async (id: string) => {
    const v = await act({ type: "drill", skill: id });
    if (v?.session) router.push("/session");
  };

  return (
    <div className="page page-wide rise">
      <PageHeader title="Progress">
        You start at the bottom and climb. Your level moves a little with every sentence, and a band is only reached when your vocabulary and grammar support it too.
      </PageHeader>

      <Card left="Reading level" right={data.cefr.provisional ? "Provisional: not enough work yet to be sure" : `${plural(data.attempts, "counted sentence")}`}>
        <div className="card-body">
          <div className="flex flex-wrap items-end justify-between gap-4">
            <span className="flex items-end gap-3">
              <span className="text-[52px] font-bold leading-[0.9] tracking-tight">{data.cefr.band}</span>
              <span className="pb-1">
                <span className="block text-[15px] font-semibold">{data.cefr.name}</span>
                <span className="block text-[12.5px] text-muted">
                  Difficulty index <CountUp value={data.level} decimals={1} /> of 100
                </span>
              </span>
            </span>
            {data.cefr.next && (
              <span className="pb-1 text-right text-[12.5px] text-muted">
                {data.cefr.held ? `Your level is there; ${data.cefr.next} is waiting on the points below` : `${Math.round(data.cefr.progress * 100)}% of the way to ${data.cefr.next}`}
              </span>
            )}
          </div>

          {/* The scale: five bands, the current one filled as far as the level has come. */}
          <div className="mt-5 grid grid-cols-5 gap-1.5" role="img" aria-label={`Band ${data.cefr.band} on a scale from Pre-A1 to B2`}>
            {BANDS.map((b, i) => {
              const at = BANDS.indexOf(data.cefr.band);
              return (
                <div key={b}>
                  <div className="meter">
                    <span style={{ width: i < at ? "100%" : i === at ? `${Math.max(6, data.cefr.progress * 100)}%` : "0%" }} />
                  </div>
                  <div className={`mt-1.5 text-[11.5px] ${i === at ? "font-semibold text-fg" : "text-faint"}`}>{b}</div>
                </div>
              );
            })}
          </div>

          {data.cefr.needs.length > 0 && (
            <div className="inset mt-5 px-4 py-3">
              <div className="text-[13px] font-semibold">To reach {data.cefr.next}</div>
              <ul className="mt-1.5 space-y-1 text-[13px] text-muted">
                {data.cefr.needs.map((n) => (
                  <li key={n} className="flex gap-2">
                    <span className="text-faint">–</span>
                    <span>{n}</span>
                  </li>
                ))}
              </ul>
            </div>
          )}
          <p className="mt-4 text-[12px] text-faint">
            A CEFR-style estimate for reading the Vulgate New Testament only. CEFR is not officially defined for Latin and also covers speaking and writing. This text is fairly simple Latin, so it cannot show more than B2.
          </p>

          {data.recent_scores.length > 1 && (
            <div className="mt-5">
              <div className="label mb-2">Last {data.recent_scores.length} sentences</div>
              <div className="flex h-12 items-end gap-1">
                {data.recent_scores.map((x, i) => (
                  <span key={i} className="flex-1 rounded-sm bg-primary" style={{ height: `${Math.max(8, x * 100)}%`, opacity: 0.35 + 0.65 * x }} title={percent(x)} />
                ))}
              </div>
            </div>
          )}
        </div>
      </Card>

      <div className="mt-4 grid grid-cols-2 gap-4 lg:grid-cols-4">
        <Stat label="This week" value={w.sentences} note={`${plural(w.sentences, "sentence")}, ${plural(w.passages, "passage")}`} />
        <Stat label="Days active" value={`${w.days} / 7`} note={w.average === null ? "No graded work yet" : `${percent(w.average)} average`} />
        <Stat label="Words learned" value={w.words_learned} note={`${w.words_stored} stored for review`} />
        <Stat
          label="Words you have shown"
          value={data.coverage.shown.toLocaleString()}
          note={`with names, they cover ${percent(data.coverage.shown_of_text)} of the text; ${percent(data.coverage.of_text)} counting common words assumed from your level`}
        />
      </div>

      <Card left="How far you have come" right={data.best_streak > 1 ? `Longest run: ${data.best_streak} days` : ""} className="mt-4">
        <div className="card-body">
          <div className="grid gap-x-8 gap-y-6 md:grid-cols-3">
            <WeekBars title="Passages read" values={data.weeks.map((x) => x.passages)} unit="passage" tone="var(--azure-line)" />
            <WeekBars title="Sentences translated" values={data.weeks.map((x) => x.sentences)} unit="sentence" tone="var(--ochre-line)" />
            <Trend title="Words you have shown" points={data.history.map((h) => ({ day: h.day, value: h.words }))} unit="words" tone="var(--sage-line)" />
          </div>
          <dl className="mt-6 grid grid-cols-2 gap-x-6 gap-y-4 border-t border-line pt-5 sm:grid-cols-4">
            {[
              { label: "Passages read", value: r.passages.toLocaleString(), note: "in all" },
              { label: "Chapters finished", value: r.chapters.toLocaleString(), note: `of ${r.chapters_total} in the New Testament` },
              { label: "Books finished", value: r.finished.length, note: r.finished.length ? r.finished.join(", ") : "none yet" },
              { label: "Sentences translated", value: r.sentences.toLocaleString(), note: "in all" },
            ].map((x) => (
              <div key={x.label}>
                <dt className="label">{x.label}</dt>
                <dd className="num mt-1 text-[24px] font-bold leading-none">{x.value}</dd>
                <dd className="mt-1 text-[12.5px] text-muted">{x.note}</dd>
              </div>
            ))}
          </dl>
        </div>
      </Card>

      <Card left="Next milestones" right={reached.length ? `${reached.length} reached` : "None reached yet"} className="mt-4">
        <div>
          {upcoming.map((m) => (
            <div key={m.kind} className="row">
              <span className="w-28 flex-none text-[12px] text-faint">{KIND[m.kind]}</span>
              <span className="min-w-0 flex-1">
                <span className="block truncate font-medium">{m.title}</span>
                <span className="mt-1.5 block max-w-[20rem]">
                  <Meter value={m.have / m.goal} />
                </span>
              </span>
              <span className="num flex-none text-[13px] text-muted">
                {m.kind === "level" ? data.cefr.band : `${m.have.toLocaleString()} of ${m.goal.toLocaleString()}`}
              </span>
            </div>
          ))}
          {reached.length > 0 && (
            <div className="flex flex-wrap gap-1.5 border-t border-line px-[22px] py-4" aria-label="Milestones reached">
              {reached.map((m) => (
                <span key={m.title} className="chip">
                  <Check size={12} /> {m.title}
                </span>
              ))}
            </div>
          )}
        </div>
      </Card>

      {w.focus && (
        <div className="card mt-4 px-5 py-4">
          <div className="label">This week&rsquo;s weak point</div>
          <div className="mt-0.5 font-medium">{w.focus.title}</div>
          <div className="text-[13px] text-muted">{w.focus.reason}. It is on today&rsquo;s plan as a drill.</div>
        </div>
      )}

      {ranked.length > 0 && (
        <Card left="Work on these" right="Lowest score first" className="mt-4">
          <div>
            {ranked.map((s, i) => (
              <div key={s.id} className="row">
                <span className="num w-5 flex-none text-[13px] font-semibold text-faint">{i + 1}</span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate font-medium">{s.name}</span>
                  <span className="block text-[12px] text-faint">
                    {s.status} · right {s.ok.toFixed(0)}, missed {s.bad.toFixed(0)}
                  </span>
                </span>
                <span className="w-24 flex-none">
                  <Meter value={s.mastery! / 100} />
                </span>
                <span className="num w-8 flex-none text-right font-semibold">{s.mastery!.toFixed(0)}</span>
                {s.tagged && (
                  <button className="btn btn-sm" onClick={() => drill(s.id)} disabled={busy !== null}>
                    Drill
                  </button>
                )}
              </div>
            ))}
          </div>
        </Card>
      )}

      <div className="mb-1 mt-8 flex flex-wrap items-center gap-x-5 gap-y-1.5">
        <h2 className="mr-auto text-[19px] font-semibold tracking-tight">Skills</h2>
        {ORDER.map((s) => (
          <span key={s} className="flex items-center gap-1.5 text-[12px] text-muted" title={MEANING[s]}>
            <StatusMark status={s} /> {s} <span className="text-faint">{data.statuses[s] ?? 0}</span>
          </span>
        ))}
      </div>
      <p className="mb-3 text-[12.5px] text-muted">
        Each skill has a score from 0 to 100. It is deliberately cautious: a few right answers do not count as mastery, and a score fades if the skill goes unpractised.
      </p>
      <div className="grid gap-4 md:grid-cols-2">
        {groups.map((g) => (
          <Card key={g} left={g}>
            <div>
              {data.skills
                .filter((s) => s.group === g)
                .map((s) => (
                  <div key={s.id} className="row !py-2.5">
                    <span className="flex-none text-muted" title={`${s.status}: ${MEANING[s.status]}`}>
                      <StatusMark status={s.status} />
                    </span>
                    <span className="min-w-0 flex-1 truncate">{s.name}</span>
                    <span className="w-20 flex-none">
                      <Meter value={(s.mastery ?? 0) / 100} />
                    </span>
                    <span className="num w-8 flex-none text-right text-[13px] font-medium" title={`right ${s.ok.toFixed(0)}, missed ${s.bad.toFixed(0)}`}>
                      {s.mastery === null ? <span className="text-faint">–</span> : s.mastery.toFixed(0)}
                    </span>
                  </div>
                ))}
            </div>
          </Card>
        ))}
      </div>
    </div>
  );
}

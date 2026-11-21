"use client";

import { useRouter } from "next/navigation";

import { Check } from "lucide-react";
import { Trend, WeekBars } from "@/components/charts";
import { StatusMark } from "@/components/ornaments";
import { Card, CountUp, ErrorNote, Meter, PageHeader, Skeleton, Stat } from "@/components/ui";
import { percent, plural, toNext } from "@/lib/format";
import { useResource, useTutor } from "@/lib/tutor";
import type { Milestone, ProgressView, Status } from "@/lib/types";

const KIND: Record<Milestone["kind"], string> = { read: "Words read", passages: "Passages", chapters: "Chapters", books: "Books", sentences: "Translating", words: "Words", streak: "Days in a row", level: "Level" };

const ORDER: Status[] = ["strong", "shaky", "weak", "rusty", "untested"];
const MEANING: Record<Status, string> = {
  strong: "reliably right",
  shaky: "right more often than not",
  weak: "often missed",
  rusty: "was strong, not practised lately",
  untested: "not enough evidence yet",
};
const STEPS = ["I", "II", "III", "IV", "V"] as const;
const CHECK = { level: "Harder Latin", vocabulary: "Vocabulary", grammar: "Grammar", reading: "Reading" } as const;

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
One level, five steps. It moves with what you read and translate, and each step has to be shown in your reading.
      </PageHeader>

      <Card left="Reading level" right={data.cefr.provisional ? "Provisional: not enough work yet to be sure" : `${plural(data.attempts, "counted sentence")}`}>
        <div className="card-body">
          <div className="flex flex-wrap items-end gap-x-4 gap-y-2">
            <span className="text-[52px] font-bold leading-[0.9] tracking-tight">{data.cefr.step}</span>
            <span className="min-w-0 flex-1 pb-0.5">
              <span className="block text-[15px] font-semibold">
                {data.cefr.band} <span className="font-normal text-muted">· {data.cefr.name}</span>
              </span>
              <span className="block max-w-[52ch] text-[13px] text-muted">{data.cefr.can}</span>
            </span>
          </div>

          {/* The scale: five steps, the current one filled as far as the level has come. */}
          <div className="mt-5 grid grid-cols-5 gap-1.5" role="img" aria-label={`${data.cefr.band} on a scale of five, ${toNext(data.cefr)}`}>
            {STEPS.map((b, i) => (
              <div key={b}>
                <div className="meter">
                  <span style={{ width: i < data.cefr.index ? "100%" : i === data.cefr.index ? `${Math.max(6, data.cefr.progress * 100)}%` : "0%" }} />
                </div>
                <div className={`mt-1.5 text-[11.5px] ${i === data.cefr.index ? "font-semibold text-fg" : "text-faint"}`}>{b}</div>
              </div>
            ))}
          </div>
          {data.cefr.next && <p className="mt-3 text-[13px] text-muted">{toNext(data.cefr).replace(/^./, (c) => c.toUpperCase())}.</p>}

          {/* What the next band asks for, each thing ticked once it is there. */}
          {data.cefr.checks.length > 0 && (
            <div className="inset mt-4 px-4 py-3">
              <div className="text-[13px] font-semibold">What {data.cefr.next} asks for</div>
              <ul className="mt-2 space-y-1.5 text-[13px]">
                {data.cefr.checks.map((c) => (
                  <li key={c.kind} className="flex gap-2.5">
                    <span className={`mt-0.5 flex h-4 w-4 flex-none items-center justify-center rounded-full ${c.met ? "bg-primary text-ink" : "border border-line-strong"}`} aria-hidden>
                      {c.met && <Check size={11} strokeWidth={3} />}
                    </span>
                    <span>
                      <span className="font-medium">{CHECK[c.kind]}</span>
                      <span className="sr-only">{c.met ? " (there)" : " (still wanted)"}</span>
                      <span className="block text-muted">{c.detail}</span>
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          )}

          {/* How it is worked out: there for anyone who wants it, out of the way for the rest. */}
          <details className="mt-4 text-[13px]">
            <summary className="cursor-pointer font-medium text-muted">How your level is worked out</summary>
            <div className="mt-3 space-y-3 text-muted">
              <p>
                Behind the band is a number from 0 to 100, on the same scale as the difficulty of the sentences: yours is{" "}
                <span className="num font-semibold text-fg">
                  <CountUp value={data.level} decimals={1} />
                </span>
                . Each result moves it by how far it was from what a reader at your level would be expected to get on a sentence that hard: better than expected and it rises, worse and it falls, as expected and it stays. It moves quickly for your first thirty sentences and less and less after, so that one good or bad day does not change the picture; a run of results far from the usual speeds it up again.
              </p>
              <p>
                A band is steadier than the number. You reach one when your level, your vocabulary, your grammar and your reading all support it, and you keep it unless your level falls well below where it starts.
              </p>
              <div>
                <div className="font-medium text-fg">What moves your level</div>
                <dl className="mt-1.5">
                  {data.influence.map((x) => (
                    <div key={x.what} className="grid gap-x-4 border-t border-line py-2 sm:grid-cols-[minmax(0,15rem)_minmax(0,1fr)]">
                      <dt>
                        <span className="block text-fg">{x.what}</span>
                        <span className="text-[12px] font-semibold uppercase tracking-wide text-faint">{x.share}</span>
                      </dt>
                      <dd>{x.why}</dd>
                    </div>
                  ))}
                </dl>
              </div>
              <p className="text-[12px] text-faint">
                The five steps are Lingua&rsquo;s own, for reading the Vulgate New Testament only: they describe what you can follow, in the way the EULALIA framework and the ACTFL Latin reading assessment describe reading, and are not CEFR levels, which are not defined for Latin. This text is fairly simple Latin; the top step is reading all of it with ease, not reading Cicero.
              </p>
            </div>
          </details>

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
        <Stat label="Words read this week" value={r.words_week.toLocaleString()} note={`${plural(w.passages, "passage")}, ${plural(w.sentences, "sentence")} translated · ${r.words.toLocaleString()} words in all`} />
        <Stat
          label="Reading pace"
          value={r.pace === null ? "–" : Math.round(r.pace)}
          note={
            r.pace === null
              ? "words a minute, once a passage has been timed"
              : `words a minute over your last five passages${r.pace_before === null ? "" : `; ${Math.round(r.pace_before)} over the five before`} · ${w.days} of 7 days active`
          }
        />
        <Stat
          label="Look-ups per 100 words"
          value={r.lookup_rate === null ? "–" : r.lookup_rate.toFixed(1)}
          note={
            r.lookup_rate === null
              ? "shown once you have read a passage"
              : r.lookup_rate_before === null
                ? "over your last five passages; falling is the aim"
                : r.lookup_rate < r.lookup_rate_before - 0.05
                  ? `down from ${r.lookup_rate_before.toFixed(1)} over the five passages before`
                  : r.lookup_rate > r.lookup_rate_before + 0.05
                    ? `up from ${r.lookup_rate_before.toFixed(1)}: the text has got harder, or you are checking more`
                    : `steady at ${r.lookup_rate_before.toFixed(1)}`
          }
        />
        <Stat
          label="Words you have shown"
          value={data.coverage.shown.toLocaleString()}
          note={`${w.words_learned} this week, ${w.words_stored} stored for review · the words you know cover ${percent(data.coverage.of_text)} of the text`}
        />
      </div>

      <Card left="How far you have come" right={[data.best_streak > 1 ? `Longest run: ${data.best_streak} days` : "", data.spare > 0 ? `${data.spare === 1 ? "a day" : `${data.spare} days`} off in hand` : ""].filter(Boolean).join(" · ")} className="mt-4">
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

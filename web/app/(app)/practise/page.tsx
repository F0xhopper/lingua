"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState, type ReactNode } from "react";
import { ArrowRight, Feather, Languages, PenLine, Repeat2, Target, Zap } from "lucide-react";
import { Quill, StatusMark } from "@/components/ornaments";
import { Card, ErrorNote, PageHeader, Skeleton, Working } from "@/components/ui";
import { plural } from "@/lib/format";
import { TONE, toneVars } from "@/lib/tones";
import { useResource, useTutor } from "@/lib/tutor";
import type { Action, SkillsView } from "@/lib/types";

const IDEAS = ["A monk copying a manuscript", "A storm at sea", "A market day in a small town", "A shepherd and his flock", "A letter to a friend"];
/** The first tab of the drills: two constructions that are easily taken for each other. */
const PAIRS = "Confusable pairs";

/** One way to practise: what it is, in a line, and the button that starts it. */
function Way({ icon, tone, title, children, note, onStart, disabled, primary }: { icon: ReactNode; tone: string; title: string; children: ReactNode; note?: ReactNode; onStart: () => void; disabled?: boolean; primary?: boolean }) {
  return (
    <button className="card flex w-full items-center gap-4 px-5 py-3.5 text-left transition-colors enabled:hover:border-line-strong disabled:opacity-60" onClick={onStart} disabled={disabled} style={toneVars(tone)}>
      <span className="tile tile-solid flex-none">{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="flex flex-wrap items-center gap-2">
          <span className="text-[15.5px] font-semibold">{title}</span>
          {note}
        </span>
        <span className="mt-0.5 block text-[13px] text-muted">{children}</span>
      </span>
      <span className={`btn btn-icon flex-none ${primary ? "btn-primary" : ""}`} aria-hidden>
        <ArrowRight size={16} />
      </span>
    </button>
  );
}

export default function PractisePage() {
  const router = useRouter();
  const { act, busy, view } = useTutor();
  const { data, error, reload } = useResource<SkillsView>("/skills");
  const [topic, setTopic] = useState("");
  const [tab, setTab] = useState(PAIRS);
  const working = busy !== null;
  const due = view?.due ?? 0;
  const composing = busy === "compose" || view?.composing === true;

  const start = async (action: Action) => {
    const v = await act(action);
    if (v?.session || v?.passage) router.push("/session");
  };
  // Generated sentences arrive as a session, a little after they are asked for.
  useEffect(() => {
    if (view?.session?.mode === "compose" && view.session.phase !== "summary") router.push("/session");
  }, [view?.session?.mode, view?.session?.phase, router]);

  const tagged = data?.skills.filter((s) => s.tagged) ?? [];
  const groups = [...new Set(tagged.map((s) => s.group))];
  const focused = tagged.filter((s) => s.focus);
  const avoided = tagged.filter((s) => s.avoid);

  return (
    <div className="page page-wide rise">
      <PageHeader title="Practise">Short sessions of sentences that support the reading. Every answer is checked by the tutor.</PageHeader>

      <div className="space-y-2.5">
        <Way icon={<PenLine size={17} strokeWidth={2} />} tone={TONE.practise} title="Translate" onStart={() => start({ type: "practise" })} disabled={working} primary>
          Whole sentences at your level, put into English. This is the one that moves your level.
        </Way>
        <Way
          icon={<Repeat2 size={17} strokeWidth={2} />}
          tone={TONE.review}
          title="Review"
          note={<span className={`chip ${due > 0 ? "chip-solid" : ""}`}>{due > 0 ? `${due} due` : "Nothing due"}</span>}
          onStart={() => start({ type: "review" })}
          disabled={working || due === 0}
        >
          {due > 0 ? "Sentences you missed, and a fresh sentence for each word that is due." : "Whatever you look up or miss today comes back here tomorrow."}
        </Way>
        {data?.recommended && (
          <Way icon={<Target size={17} strokeWidth={2} />} tone={TONE.drill} title={data.recommended.title} note={<span className="chip">Suggested for you</span>} onStart={() => start({ type: "recommended" })} disabled={working}>
            {data.recommended.reason}.
          </Way>
        )}
        <Way icon={<Zap size={17} strokeWidth={2} />} tone={TONE.drill} title="Forms warm-up" onStart={() => start({ type: "warmup" })} disabled={working}>
          Eight questions on the case or tense of one word. Two minutes, no typing.
        </Way>
        <Way icon={<Languages size={17} strokeWidth={2} />} tone={TONE.compose} title="Write Latin" onStart={() => start({ type: "write" })} disabled={working}>
          A short English sentence to put into Latin. It trains endings, not your reading level.
        </Way>
      </div>

      {error && <div className="mt-4"><ErrorNote message={error} retry={reload} /></div>}
      {!data && !error && <div className="mt-6"><Skeleton /></div>}
      {data && (
        <>
          <h2 className="mb-1 mt-9 text-[19px] font-semibold tracking-tight" id="drill">
            Drill one thing
          </h2>
          <p className="mb-3 max-w-[62ch] text-[13px] text-muted">
            Ten sentences that all contain one construction, easiest first, after a short explanation. The full explanations are in <Link href="/grammar" className="underline underline-offset-2">Grammar</Link>.
          </p>
          <div className="tabs !static" role="tablist" aria-label="Kinds of drill">
            {[PAIRS, ...groups].map((g) => (
              <button key={g} role="tab" aria-selected={g === tab} className="tab" onClick={() => setTab(g)}>
                {g}
              </button>
            ))}
          </div>
          <Card className="mt-3">
            {tab === PAIRS ? (
              <div className="grid sm:grid-cols-2">
                {data.contrasts.map((c) => (
                  <button key={c.id} className="row sm:[&:nth-child(2)]:border-t-0 sm:odd:border-r sm:odd:border-line" onClick={() => start({ type: "contrast", id: c.id })} disabled={working || c.count < 4} title={c.card}>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate">{c.name}</span>
                      <span className="block text-[12px] text-faint">{c.count < 4 ? "Too few in the current sources" : "Both mixed together"}</span>
                    </span>
                    <ArrowRight size={14} className="flex-none text-faint" />
                  </button>
                ))}
              </div>
            ) : (
              <div>
                {tagged
                  .filter((s) => s.group === tab)
                  .map((s) => (
                    <div key={s.id} className="row">
                      <span className="flex-none text-muted" title={s.status}>
                        <StatusMark status={s.status} />
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block truncate">{s.name}</span>
                        <span className="block text-[12px] text-faint">
                          {s.status}
                          {s.mastery !== null && ` · score ${s.mastery.toFixed(0)}`}
                          {(s.count ?? 0) === 0 && " · none in the current sources"}
                        </span>
                      </span>
                      <Link className="btn btn-sm btn-quiet" href={`/grammar#${s.id}`} aria-label={`Explain ${s.name}`}>
                        Explain
                      </Link>
                      <button className="btn btn-sm" onClick={() => start({ type: "drill", skill: s.id })} disabled={working || (s.count ?? 0) === 0} aria-label={`Drill ${s.name}`}>
                        Drill
                      </button>
                    </div>
                  ))}
              </div>
            )}
          </Card>

          <h2 className="mb-1 mt-9 text-[19px] font-semibold tracking-tight" id="generate">
            Sentences written for you
          </h2>
          <p className="mb-3 max-w-[62ch] text-[13px] text-muted">Five new sentences to translate, on a subject you choose, at your level and using your focus skills.</p>
          <Card>
            <div className="card-body">
              {composing ? (
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <Working>Writing five sentences. This takes about half a minute</Working>
                  <button className="btn btn-sm" onClick={() => act({ type: "cancel_wait" })}>
                    Cancel
                  </button>
                </div>
              ) : (
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    void act({ type: "compose", topic });
                  }}
                >
                  <input className="field" placeholder="A subject, or leave empty for varied ones" value={topic} onChange={(e) => setTopic(e.target.value)} maxLength={200} aria-label="Subject for the sentences" />
                  <div className="mt-3 flex flex-wrap gap-1.5">
                    {IDEAS.map((i) => (
                      <button key={i} type="button" className="chip transition-colors hover:text-fg" onClick={() => setTopic(i)}>
                        {i}
                      </button>
                    ))}
                  </div>
                  <div className="mt-5 flex flex-wrap items-center justify-between gap-3">
                    <span className="flex items-center gap-2 text-[12.5px] text-faint">
                      <Quill size={13} /> Never presented as Scripture. They train skills but do not move your level.
                    </span>
                    <button className="btn btn-primary" disabled={working}>
                      <Feather size={15} /> Generate
                    </button>
                  </div>
                </form>
              )}
            </div>
          </Card>

          {/* Focus and avoid are preferences, not sessions: they are set with the other settings. */}
          <p className="mt-6 text-[13px] text-muted">
            {focused.length || avoided.length
              ? `Practice leans towards ${plural(focused.length, "focus skill")} and leaves out ${avoided.length}. `
              : "Practice follows your weak points. "}
            <Link href="/settings#focus" className="underline underline-offset-2">
              Choose what it leans towards
            </Link>
          </p>
        </>
      )}
    </div>
  );
}

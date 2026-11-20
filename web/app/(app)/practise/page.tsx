"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useState, type ReactNode } from "react";
import { ArrowRight, Feather, Languages, PenLine, Repeat2, Target, Zap } from "lucide-react";
import { Quill, StatusMark } from "@/components/ornaments";
import { Card, ErrorNote, PageHeader, Skeleton, Working } from "@/components/ui";
import { api } from "@/lib/api";
import { plural } from "@/lib/format";
import { TONE, toneVars } from "@/lib/tones";
import { useResource, useTutor } from "@/lib/tutor";
import type { Action, SkillsView } from "@/lib/types";

const IDEAS = ["A monk copying a manuscript", "A storm at sea", "A market day in a small town", "A shepherd and his flock", "A letter to a friend"];

/** One way to practise: what it is, in a sentence, and the button that starts it. */
function Way({ icon, tone, title, children, note, onStart, disabled, primary }: { icon: ReactNode; tone: string; title: string; children: ReactNode; note?: ReactNode; onStart: () => void; disabled?: boolean; primary?: boolean }) {
  return (
    <button className="card flex w-full items-start gap-4 px-5 py-4 text-left transition-colors enabled:hover:border-line-strong disabled:opacity-60" onClick={onStart} disabled={disabled} style={toneVars(tone)}>
      <span className="tile tile-solid mt-0.5 flex-none">{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="flex flex-wrap items-center gap-2">
          <span className="text-[15.5px] font-semibold">{title}</span>
          {note}
        </span>
        <span className="mt-0.5 block text-[13px] text-muted">{children}</span>
      </span>
      <span className={`btn btn-icon mt-0.5 flex-none ${primary ? "btn-primary" : ""}`} aria-hidden>
        <ArrowRight size={16} />
      </span>
    </button>
  );
}

export default function PractisePage() {
  const router = useRouter();
  const { act, busy, safely, view } = useTutor();
  const { data, error, reload, setData } = useResource<SkillsView>("/skills");
  const [wish, setWish] = useState("");
  const [topic, setTopic] = useState("");
  const working = busy !== null;
  const ai = view?.ai ?? data?.ai ?? false;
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

  const toggle = (id: string, list: "focus" | "avoid") => safely(async () => setData(await api<SkillsView>("/skills/toggle", { id, list })));
  const describe = async () => {
    if (!wish.trim()) return;
    await act({ type: "focus_text", text: wish });
    setWish("");
    void reload();
  };

  const groups = data ? [...new Set(data.skills.filter((s) => s.tagged).map((s) => s.group))] : [];
  const focused = data?.skills.filter((s) => s.focus) ?? [];
  const avoided = data?.skills.filter((s) => s.avoid) ?? [];

  return (
    <div className="page page-wide rise">
      <PageHeader title="Practise">
        Everything that supports the reading. Each of these is a short session of sentences; they differ in which sentences you get and what you do with them.
      </PageHeader>

      <div className="space-y-3">
        <Way icon={<PenLine size={17} strokeWidth={2} />} tone={TONE.practise} title="Translate" onStart={() => start({ type: "practise" })} disabled={working} primary>
          Sentences at your level, mostly from the book you are reading, with at most a word or two you do not know. You put each into English and see exactly what you missed. This is the one that moves your level.
        </Way>
        <Way
          icon={<Repeat2 size={17} strokeWidth={2} />}
          tone={TONE.review}
          title="Review"
          note={<span className={`chip ${due > 0 ? "chip-solid" : ""}`}>{due > 0 ? `${due} due` : "Nothing due"}</span>}
          onStart={() => start({ type: "review" })}
          disabled={working || due === 0}
        >
          {due > 0
            ? "Sentences you missed before, and a fresh sentence for each word that is due. Each comes back at a longer interval once you get it right."
            : "Nothing is waiting. Whatever you look up or miss today comes back here tomorrow, then at longer and longer intervals."}
        </Way>
        {data?.recommended && (
          <Way icon={<Target size={17} strokeWidth={2} />} tone={TONE.drill} title={data.recommended.title} note={<span className="chip">Suggested for you</span>} onStart={() => start({ type: "recommended" })} disabled={working}>
            {data.recommended.reason}. A run of sentences that all contain it, easiest first, after a short explanation.
          </Way>
        )}
        <Way icon={<Zap size={17} strokeWidth={2} />} tone={TONE.drill} title="Forms warm-up" onStart={() => start({ type: "warmup" })} disabled={working}>
          Eight quick questions on the case or tense of one word. Two minutes, no typing.
        </Way>
        <Way icon={<Languages size={17} strokeWidth={2} />} tone={TONE.compose} title="Write Latin" onStart={() => start({ type: "write" })} disabled={working}>
          The other direction: a short English sentence to put into Latin. {ai ? "The tutor accepts any correct Latin, not only the Vulgate’s wording, and shows what to fix." : "You compare your Latin with the Vulgate’s and rate it yourself."} It trains endings; it does not move your reading level.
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
            A run of sentences that all contain one construction, easiest first, so you see it many times in a row. Each drill opens with a short explanation; the full one is in <Link href="/grammar" className="underline underline-offset-2">Grammar</Link>.
          </p>
          <div className="space-y-4">
            <Card left="Confusable pairs" right="Both mixed together">
              <div className="grid sm:grid-cols-2">
                {data.contrasts.map((c) => (
                  <button key={c.id} className="row sm:[&:nth-child(2)]:border-t-0 sm:odd:border-r sm:odd:border-line" onClick={() => start({ type: "contrast", id: c.id })} disabled={working || c.count < 4} title={c.card}>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate">{c.name}</span>
                      <span className="block text-[12px] text-faint">{c.count < 4 ? "Too few in the current sources" : `${c.count.toLocaleString()} sentences`}</span>
                    </span>
                    <ArrowRight size={14} className="flex-none text-faint" />
                  </button>
                ))}
              </div>
            </Card>

            {groups.map((g) => (
              <Card key={g} left={g}>
                <div>
                  {data.skills
                    .filter((s) => s.tagged && s.group === g)
                    .map((s) => (
                      <div key={s.id} className="row">
                        <span className="flex-none text-muted" title={s.status}>
                          <StatusMark status={s.status} />
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block truncate">{s.name}</span>
                          <span className="block text-[12px] text-faint">
                            {s.status}
                            {s.mastery !== null && ` · score ${s.mastery.toFixed(0)}`} · {plural(s.count ?? 0, "sentence")}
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
              </Card>
            ))}
          </div>

          <h2 className="mb-1 mt-9 text-[19px] font-semibold tracking-tight" id="generate">
            Sentences written for you
          </h2>
          <p className="mb-3 max-w-[62ch] text-[13px] text-muted">
            When the New Testament has too few examples of something, the tutor can write five new sentences to translate, on a subject you choose, at your level and using your focus skills.
          </p>
          <Card left="Generate sentences" right={ai ? "" : "Needs the model"}>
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
                  <input className="field" placeholder="A subject, or leave empty for varied ones" value={topic} onChange={(e) => setTopic(e.target.value)} maxLength={200} disabled={!ai} aria-label="Subject for the sentences" />
                  <div className="mt-3 flex flex-wrap gap-1.5">
                    {IDEAS.map((i) => (
                      <button key={i} type="button" className="chip transition-colors hover:text-fg" onClick={() => setTopic(i)} disabled={!ai}>
                        {i}
                      </button>
                    ))}
                  </div>
                  <div className="mt-5 flex flex-wrap items-center justify-between gap-3">
                    <span className="flex items-center gap-2 text-[12.5px] text-faint">
                      <Quill size={13} /> Never presented as Scripture. They train skills but do not move your level.
                    </span>
                    <button className="btn btn-primary" disabled={working || !ai}>
                      <Feather size={15} /> Generate
                    </button>
                  </div>
                  {!ai && <p className="mt-3 text-[13px] text-muted">This needs the tutor&rsquo;s model, which is not configured on this server.</p>}
                </form>
              )}
            </div>
          </Card>

          <h2 className="mb-1 mt-9 text-[19px] font-semibold tracking-tight" id="focus">
            What practice leans towards
          </h2>
          <p className="mb-3 max-w-[62ch] text-[13px] text-muted">
            These are preferences, not sessions. They change which sentences Translate and the generated sentences give you: more of what you focus on, none of what you avoid for now.
          </p>
          <Card
            left={focused.length || avoided.length ? `${plural(focused.length, "focus skill")}, ${avoided.length} avoided` : "Nothing set: practice follows your weak points"}
            right={
              focused.length || avoided.length ? (
                <button className="text-[12.5px] text-muted underline-offset-2 hover:underline" onClick={() => safely(async () => setData(await api<SkillsView>("/skills/clear", {})))}>
                  Clear focus and avoid
                </button>
              ) : (
                ""
              )
            }
          >
            <div className="card-body">
              <form
                className="flex gap-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  void describe();
                }}
              >
                <input
                  className="field !py-2"
                  placeholder={data.ai ? "In your own words: more subjunctives, no gerunds for now" : "Describing it in your own words needs the model; use the buttons below"}
                  value={wish}
                  onChange={(e) => setWish(e.target.value)}
                  disabled={!data.ai}
                  maxLength={500}
                  aria-label="What you want to work on, in your own words"
                />
                <button className="btn flex-none" disabled={working || !data.ai || !wish.trim()}>
                  Set
                </button>
              </form>
              <div className="mt-5 space-y-4">
                {groups.map((g) => (
                  <div key={g}>
                    <div className="label mb-2">{g}</div>
                    <div className="grid gap-x-6 gap-y-1.5 sm:grid-cols-2">
                      {data.skills
                        .filter((s) => s.tagged && s.group === g)
                        .map((s) => (
                          <div key={s.id} className="flex items-center gap-2">
                            <span className="min-w-0 flex-1 truncate text-[13.5px]">{s.name}</span>
                            <button className="chip !h-7" onClick={() => toggle(s.id, "focus")} aria-pressed={s.focus} aria-label={`Focus on ${s.name}`} style={s.focus ? { background: "var(--primary)", color: "var(--ink)" } : undefined}>
                              Focus
                            </button>
                            <button className="chip !h-7" onClick={() => toggle(s.id, "avoid")} aria-pressed={s.avoid} aria-label={`Avoid ${s.name}`} style={s.avoid ? { background: "var(--primary)", color: "var(--ink)" } : undefined}>
                              Avoid
                            </button>
                          </div>
                        ))}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </Card>
        </>
      )}
    </div>
  );
}

"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { ArrowRight, Ban, Target, Zap } from "lucide-react";
import { StatusMark } from "@/components/ornaments";
import { Card, ErrorNote, PageHeader, Skeleton } from "@/components/ui";
import { api } from "@/lib/api";
import { TONE, toneVars } from "@/lib/tones";
import { useResource, useTutor } from "@/lib/tutor";
import type { Action, SkillsView } from "@/lib/types";

export default function DrillPage() {
  const router = useRouter();
  const { act, busy, safely } = useTutor();
  const { data, error, reload, setData } = useResource<SkillsView>("/skills");
  const [word, setWord] = useState("");
  const [wish, setWish] = useState("");
  const working = busy !== null;

  const start = async (action: Action) => {
    const v = await act(action);
    if (v?.session) router.push("/session");
  };
  const toggle = (id: string, list: "focus" | "avoid") => safely(async () => setData(await api<SkillsView>("/skills/toggle", { id, list })));
  const describe = async () => {
    if (!wish.trim()) return;
    await act({ type: "focus_text", text: wish });
    setWish("");
    void reload();
  };

  const groups = data ? [...new Set(data.skills.filter((s) => s.tagged).map((s) => s.group))] : [];
  const marked = data ? data.skills.some((s) => s.focus || s.avoid) : false;

  return (
    <div className="page page-wide rise">
      <PageHeader title="Drill">
        A run of sentences that all contain one thing, easiest first, so you see it many times in a row. The rest of each sentence is kept within your reach.
      </PageHeader>
      {error && <ErrorNote message={error} retry={reload} />}
      {!data && !error && <Skeleton />}
      {data && (
        <div className="space-y-4">
          {data.recommended && (
            <button className="card flex w-full items-center gap-4 px-5 py-4 text-left transition-colors hover:border-line-strong" onClick={() => start({ type: "recommended" })} disabled={working}>
              <span className="min-w-0 flex-1">
                <span className="label">Suggested for you</span>
                <span className="mt-0.5 block text-[15.5px] font-medium">{data.recommended.title}</span>
                <span className="text-[13px] text-muted">{data.recommended.reason}</span>
              </span>
              <span className="btn btn-primary btn-icon flex-none">
                <ArrowRight size={16} />
              </span>
            </button>
          )}

          <button className="card flex w-full items-center gap-4 px-5 py-4 text-left transition-colors hover:bg-raised" onClick={() => start({ type: "warmup" })} disabled={working} style={toneVars(TONE.drill)}>
            <span className="tile tile-solid">
              <Zap size={17} strokeWidth={2} />
            </span>
            <span className="min-w-0 flex-1">
              <span className="block text-[15.5px] font-semibold">Forms warm-up</span>
              <span className="text-[13px] text-muted">Eight quick questions on case and tense. Two minutes, no typing.</span>
            </span>
            <ArrowRight size={18} className="flex-none text-faint" />
          </button>

          <div className="grid gap-4 md:grid-cols-2">
            <Card left="A word" right="Any form">
              <form
                className="card-body flex gap-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (word.trim()) void start({ type: "word", text: word.trim() });
                }}
              >
                <input className="field serif !py-2 !text-[17px]" placeholder="e.g. dico, gratia, venit" value={word} onChange={(e) => setWord(e.target.value)} lang="la" autoCapitalize="none" autoCorrect="off" spellCheck={false} aria-label="Word to drill" />
                <button className="btn btn-primary flex-none" disabled={working || !word.trim()}>
                  Drill
                </button>
              </form>
            </Card>
            <Card left="In your own words" right={data.ai ? "" : "Needs the model"}>
              <form
                className="card-body flex gap-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  void describe();
                }}
              >
                <input className="field !py-2" placeholder="e.g. more subjunctives, no gerunds for now" value={wish} onChange={(e) => setWish(e.target.value)} disabled={!data.ai} maxLength={500} aria-label="What you want to work on" />
                <button className="btn flex-none" disabled={working || !data.ai || !wish.trim()}>
                  Set
                </button>
              </form>
            </Card>
          </div>

          <Card left="Confusable pairs">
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
                          {s.mastery !== null && ` · score ${s.mastery.toFixed(0)}`} · {(s.count ?? 0).toLocaleString()} sentences
                        </span>
                      </span>
                      <button className="btn btn-icon btn-quiet !h-8 !w-8" onClick={() => toggle(s.id, "focus")} aria-pressed={s.focus} aria-label={`Focus on ${s.name}`} title="Focus: practice leans towards this" style={s.focus ? { background: "var(--primary)", color: "var(--ink)" } : undefined}>
                        <Target size={14} />
                      </button>
                      <button className="btn btn-icon btn-quiet !h-8 !w-8" onClick={() => toggle(s.id, "avoid")} aria-pressed={s.avoid} aria-label={`Avoid ${s.name}`} title="Avoid: practice steers away from this" style={s.avoid ? { background: "var(--primary)", color: "var(--ink)" } : undefined}>
                        <Ban size={14} />
                      </button>
                      <button className="btn btn-sm" onClick={() => start({ type: "drill", skill: s.id })} disabled={working || (s.count ?? 0) === 0}>
                        Drill
                      </button>
                    </div>
                  ))}
              </div>
            </Card>
          ))}

          {marked && (
            <div className="flex justify-end">
              <button className="btn btn-sm btn-quiet" onClick={() => safely(async () => setData(await api<SkillsView>("/skills/clear", {})))}>
                Clear focus and avoid
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

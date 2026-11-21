"use client";

import { useState } from "react";
import { ErrorNote, Skeleton } from "@/components/ui";
import { api } from "@/lib/api";
import { plural } from "@/lib/format";
import { useResource, useTutor } from "@/lib/tutor";
import type { SkillsView } from "@/lib/types";

/**
 * What practice leans towards: skills to see more of, and skills to leave out for now.
 * These are preferences, not sessions, so they are kept with the other settings.
 */
export function FocusEditor() {
  const { act, busy, safely } = useTutor();
  const { data, error, reload, setData } = useResource<SkillsView>("/skills");
  const [wish, setWish] = useState("");
  const working = busy !== null;

  if (error) return <div className="card-body"><ErrorNote message={error} retry={reload} /></div>;
  if (!data) return <div className="card-body"><Skeleton /></div>;

  const toggle = (id: string, list: "focus" | "avoid") => safely(async () => setData(await api<SkillsView>("/skills/toggle", { id, list })));
  const describe = async () => {
    if (!wish.trim()) return;
    await act({ type: "focus_text", text: wish });
    setWish("");
    void reload();
  };
  const tagged = data.skills.filter((s) => s.tagged);
  const groups = [...new Set(tagged.map((s) => s.group))];
  const focused = tagged.filter((s) => s.focus).length;
  const avoided = tagged.filter((s) => s.avoid).length;

  return (
    <div className="card-body">
      <div className="mb-4 flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 text-[13px] text-muted">
        <span>{focused || avoided ? `${plural(focused, "focus skill")}, ${avoided} avoided` : "Nothing set: practice follows your weak points."}</span>
        {(focused > 0 || avoided > 0) && (
          <button className="text-[12.5px] underline-offset-2 hover:underline" onClick={() => safely(async () => setData(await api<SkillsView>("/skills/clear", {})))}>
            Clear focus and avoid
          </button>
        )}
      </div>
      <form
        className="flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void describe();
        }}
      >
        <input
          className="field !py-2"
          placeholder="In your own words: more subjunctives, no gerunds for now"
          value={wish}
          onChange={(e) => setWish(e.target.value)}
          maxLength={500}
          aria-label="What you want to work on, in your own words"
        />
        <button className="btn flex-none" disabled={working || !wish.trim()}>
          Set
        </button>
      </form>
      <div className="mt-5 space-y-4">
        {groups.map((g) => (
          <div key={g}>
            <div className="label mb-2">{g}</div>
            <div className="grid gap-x-6 gap-y-1.5 sm:grid-cols-2">
              {tagged
                .filter((s) => s.group === g)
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
  );
}

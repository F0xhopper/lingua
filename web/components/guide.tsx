"use client";

import type { ReactNode } from "react";
import { Lightbulb } from "lucide-react";
import { useTutor } from "@/lib/tutor";

/**
 * An explanation shown the first time a learner meets a screen, until they say they have
 * read it. That is kept with the account, so it is not shown again on another device.
 */
export function Guide({ id, title, children }: { id: "reading" | "sentence" | "write"; title: string; children: ReactNode }) {
  const { view, act, busy } = useTutor();
  if (!view || view.seen.includes(id)) return null;
  return (
    <section className="card mb-5 px-5 py-4" aria-label={title}>
      <div className="flex items-start gap-3.5">
        <span className="tile tile-sm mt-0.5 flex-none">
          <Lightbulb size={15} strokeWidth={1.9} />
        </span>
        <div className="min-w-0 flex-1">
          <h2 className="text-[15px] font-semibold">{title}</h2>
          <div className="guide mt-1.5 text-[13.5px] text-muted">{children}</div>
          <div className="mt-3 flex justify-end">
            <button className="btn btn-sm" onClick={() => act({ type: "seen", guide: id })} disabled={busy !== null}>
              Got it
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}

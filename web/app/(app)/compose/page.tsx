"use client";

import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import { Quill } from "@/components/ornaments";
import { Card, PageHeader, Working } from "@/components/ui";
import { useTutor } from "@/lib/tutor";

const IDEAS = ["A monk copying a manuscript", "A storm at sea", "A market day in a small town", "A shepherd and his flock", "A letter to a friend"];

export default function ComposePage() {
  const router = useRouter();
  const { act, busy, view } = useTutor();
  const [topic, setTopic] = useState("");
  const composing = busy === "compose" || view?.composing === true;

  // The sentences arrive as a session.
  useEffect(() => {
    if (view?.session?.mode === "compose" && view.session.phase !== "summary") router.push("/session");
  }, [view?.session?.mode, view?.session?.phase, router]);

  return (
    <div className="page rise">
      <PageHeader title="Compose">
        The tutor writes five new practice sentences on a subject you choose, at your level and using your focus skills. Useful when the Gospels have too few examples of something.
      </PageHeader>
      <Card left="Subject">
        <div className="card-body">
          {composing ? (
            <div className="flex flex-wrap items-center justify-between gap-3">
              <Working>Composing five sentences. This takes about half a minute</Working>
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
              <input className="field" placeholder="Leave empty for varied subjects" value={topic} onChange={(e) => setTopic(e.target.value)} maxLength={200} disabled={view !== null && !view.ai} aria-label="Subject" />
              <div className="mt-3 flex flex-wrap gap-1.5">
                {IDEAS.map((i) => (
                  <button key={i} type="button" className="chip transition-colors hover:text-fg" onClick={() => setTopic(i)}>
                    {i}
                  </button>
                ))}
              </div>
              <div className="mt-5 flex items-center justify-between gap-3">
                <span className="flex items-center gap-2 text-[12.5px] text-faint">
                  <Quill size={13} /> Never presented as Scripture. They train skills but do not move your level.
                </span>
                <button className="btn btn-primary" disabled={busy !== null || (view !== null && !view.ai)}>
                  Compose
                </button>
              </div>
              {view !== null && !view.ai && <p className="mt-3 text-[13px] text-muted">Composing needs the tutor&rsquo;s model, which is not configured on this server.</p>}
            </form>
          )}
        </div>
      </Card>
    </div>
  );
}

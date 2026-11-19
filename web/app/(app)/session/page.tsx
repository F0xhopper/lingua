"use client";

import { useRouter } from "next/navigation";
import { useEffect } from "react";
import { Passage } from "@/components/passage";
import { Session } from "@/components/session";
import { ErrorNote, Skeleton, Working } from "@/components/ui";
import { useTutor } from "@/lib/tutor";

export default function SessionPage() {
  const router = useRouter();
  const { view, failed, notice, refresh } = useTutor();
  const idle = view !== null && !view.passage && !view.session && !view.composing;
  // With nothing in progress there is nothing to show here: go back to today.
  useEffect(() => {
    if (idle) router.replace("/");
  }, [idle, router]);

  if (!view)
    return <div className="page">{failed ? <ErrorNote message={notice ?? "Could not load your session."} retry={() => void refresh()} /> : <Skeleton kind="session" />}</div>;
  if (view.passage) return <Passage key={view.passage.title} p={view.passage} />;
  if (view.session) {
    // A new sentence (or a second try at one) starts with fresh local state.
    const ex = view.session.exercise;
    return <Session key={ex ? `${ex.source}${ex.id}:${view.session.retry}` : view.session.phase} s={view.session} />;
  }
  return (
    <div className="page">
      <div className="card card-body">{view.composing ? <Working>The tutor is composing sentences for you</Working> : <Skeleton kind="session" rows={1} />}</div>
    </div>
  );
}

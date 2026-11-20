"use client";

import { useRouter } from "next/navigation";
import { useMemo, useState } from "react";
import { Card, Empty, ErrorNote, PageHeader, Skeleton } from "@/components/ui";
import { api } from "@/lib/api";
import { plural, relativeDay } from "@/lib/format";
import { useReading } from "@/lib/hooks";
import { useResource, useTutor } from "@/lib/tutor";
import type { WordsView } from "@/lib/types";

export default function WordsPage() {
  const router = useRouter();
  const { act, busy, safely } = useTutor();
  const { data, error, reload, setData } = useResource<WordsView>("/words");
  const [query, setQuery] = useState("");
  const [onlyDue, setOnlyDue] = useState(false);
  const [word, setWord] = useState("");
  const working = busy !== null;
  const macrons = useReading().reading.macrons === "on";

  const shown = useMemo(() => {
    if (!data) return [];
    const q = query.trim().toLowerCase();
    return data.words.filter((w) => (!onlyDue || w.due <= data.now) && (!q || w.lemma.toLowerCase().includes(q) || w.gloss.toLowerCase().includes(q)));
  }, [data, query, onlyDue]);

  const drill = async (lemma: string) => {
    const v = await act({ type: "word", text: lemma });
    if (v?.session) router.push("/session");
  };
  const review = async () => {
    const v = await act({ type: "review" });
    if (v?.session) router.push("/session");
  };

  return (
    <div className="page page-wide rise">
      <PageHeader title="Words">
        Every word you looked up, marked as unsure or got wrong. Each returns in a fresh sentence just before you would forget it, at longer and longer intervals.
      </PageHeader>
      {error && <ErrorNote message={error} retry={reload} />}
      {!data && !error && <Skeleton />}
      {data && (
        <div className="mb-5">
          <Card left="Drill any word" right="Any form">
            <form
              className="card-body flex gap-2"
              onSubmit={(e) => {
                e.preventDefault();
                if (word.trim()) void drill(word.trim());
              }}
            >
              <input className="field serif !py-2 !text-[17px]" placeholder="e.g. dico, gratia, venit" value={word} onChange={(e) => setWord(e.target.value)} lang="la" autoCapitalize="none" autoCorrect="off" spellCheck={false} aria-label="Word to drill" />
              <button className="btn btn-primary flex-none" disabled={working || !word.trim()}>
                Drill
              </button>
            </form>
          </Card>
        </div>
      )}
      {data && data.words.length === 0 && (
        <Empty motto="Tabula rasa" meaning="A clean slate">
          Words appear here as you look them up or miss them while practising and reading.
        </Empty>
      )}
      {data && data.words.length > 0 && (
        <>
          <div className="mb-4 flex flex-wrap items-center gap-2">
            <input className="field !w-auto min-w-[12rem] flex-1 !py-2" placeholder="Search Latin or English" value={query} onChange={(e) => setQuery(e.target.value)} aria-label="Search words" />
            <button className="btn btn-sm" onClick={() => setOnlyDue(!onlyDue)} aria-pressed={onlyDue} style={onlyDue ? { background: "var(--primary)", color: "var(--ink)" } : undefined}>
              Due now · {data.due}
            </button>
            <button className="btn btn-sm btn-primary" onClick={review} disabled={working || data.due === 0}>
              Review
            </button>
          </div>
          <Card left={plural(shown.length, "word")} right="Next review">
            <div>
              {shown.length === 0 && <p className="card-body text-muted">Nothing matches.</p>}
              {shown.map((w) => (
                <div key={w.lemma} className="row flex-wrap">
                  <span className="min-w-[9rem] flex-1">
                    <span className="serif text-[19px] italic" lang="la">
                      {(macrons && w.long) || w.lemma}
                    </span>
                    <span className="block text-[13px] text-muted">{w.gloss || "no gloss recorded"}</span>
                  </span>
                  <span className="text-right text-[12.5px]">
                    <span className={w.due <= data.now ? "font-medium" : "text-muted"}>{relativeDay(w.due, data.now)}</span>
                    <span className="block text-faint">{w.lapses <= 0 ? "stored" : w.lapses === 1 ? "missed once" : `missed ${w.lapses} times`}</span>
                  </span>
                  <span className="flex gap-1.5">
                    <button className="btn btn-sm" onClick={() => drill(w.lemma)} disabled={working}>
                      Drill
                    </button>
                    <button className="btn btn-sm btn-quiet" onClick={() => safely(async () => setData(await api<WordsView>("/words/known", { lemma: w.lemma })))} title="Take it out of review and count it as known">
                      I know it
                    </button>
                  </span>
                </div>
              ))}
            </div>
          </Card>
        </>
      )}
    </div>
  );
}

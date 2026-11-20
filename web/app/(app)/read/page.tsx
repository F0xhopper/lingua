"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { ArrowRight, Check } from "lucide-react";
import { Card, ErrorNote, Meter, PageHeader, Skeleton } from "@/components/ui";
import { api } from "@/lib/api";
import { percent } from "@/lib/format";
import { TONE, toneVars } from "@/lib/tones";
import { useResource, useTutor } from "@/lib/tutor";
import type { Action, BookRow, BooksView } from "@/lib/types";

const FIT_NOTE: Record<BookRow["fit"], string> = {
  comfortable: "Within your reach",
  "a stretch": "Readable with some lookups",
  "hard for now": "Well above your level for now",
};

export default function ReadPage() {
  const router = useRouter();
  const { act, busy, safely } = useTutor();
  const { data, error, reload, setData } = useResource<BooksView>("/books");
  const [confirm, setConfirm] = useState<number | null>(null);
  const working = busy !== null;

  const start = async (action: Action) => {
    const v = await act(action);
    if (v?.session || v?.passage) router.push("/session");
  };
  const restart = async (id: number) => {
    setConfirm(null);
    await safely(async () => setData(await api<BooksView>("/books/restart", { book_id: id })));
  };

  const next = data?.books.find((b) => b.id === data.recommended);
  const whole = data?.books.filter((b) => !b.partial) ?? [];
  const partial = data?.books.filter((b) => b.partial) ?? [];

  const row = (b: BookRow, i: number | null) => {
    const share = b.sentences ? b.read / b.sentences : 0;
    const current = data!.last_book === b.id && !b.finished;
    return (
      <div key={b.id} className="row flex-wrap">
        {i !== null && <span className="num w-5 flex-none text-[13px] font-semibold text-faint">{i + 1}</span>}
        <div className="min-w-[11rem] flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[15px] font-medium">{b.name}</span>
            {current && (
              <span className="chip chip-solid" style={toneVars(TONE.read)}>
                Reading
              </span>
            )}
            {b.finished && (
              <span className="chip">
                <Check size={12} /> Read
              </span>
            )}
            {!b.finished && !current && <span className="chip" title={FIT_NOTE[b.fit]}>{b.fit}</span>}
          </div>
          <div className="mt-0.5 text-[12.5px] text-muted">
            {b.place ? `After ${b.place} · ${percent(share)} read` : `${b.chapters} chapters · ${b.sentences.toLocaleString()} sentences`}
          </div>
          <div className="mt-2 flex max-w-[18rem] items-center gap-2" title={`Average difficulty ${b.difficulty.toFixed(0)} of 100`}>
            <span className="w-14 flex-none text-[11.5px] text-faint">{b.place ? "Read" : "Difficulty"}</span>
            <span className="flex-1" style={toneVars(b.place ? TONE.read : "var(--faint)")}>
              <Meter value={b.place ? share : b.difficulty / 100} />
            </span>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {confirm === b.id ? (
            <>
              <span className="text-[12.5px] text-muted">Start {b.name} from the beginning?</span>
              <button className="btn btn-sm" onClick={() => restart(b.id)}>
                Yes, start again
              </button>
              <button className="btn btn-sm btn-quiet" onClick={() => setConfirm(null)}>
                No
              </button>
            </>
          ) : (
            <>
              {b.place && (
                <button className="btn btn-sm btn-quiet" onClick={() => setConfirm(b.id)}>
                  Start again
                </button>
              )}
              {!b.finished && (
                <>
                  <button className="btn btn-sm btn-quiet" onClick={() => start({ type: "read_sentences", book_id: b.id })} disabled={working} aria-label={`${b.name}: translate it one sentence at a time`}>
                    By sentence
                  </button>
                  <button className="btn btn-sm btn-quiet" onClick={() => start({ type: "read_on", book_id: b.id })} disabled={working} aria-label={`${b.name}: keep reading with no questions`}>
                    No questions
                  </button>
                  <button className={`btn btn-sm ${current ? "btn-primary" : ""}`} onClick={() => start({ type: "read", book_id: b.id })} disabled={working}>
                    {b.place ? "Read on" : "Begin"}
                  </button>
                </>
              )}
            </>
          )}
        </div>
      </div>
    );
  };

  return (
    <div className="page page-wide rise">
      <PageHeader title="Read">
        Reading is the main thing. You read a few sentences in a row for their meaning, looking up what you need, and translate only what you did not follow.
      </PageHeader>
      {error && <ErrorNote message={error} retry={reload} />}
      {!data && !error && <Skeleton kind="read" rows={6} />}
      {data && (
        <div className="space-y-4">
          {next && (
            <button className="card flex w-full items-center gap-4 px-5 py-4 text-left transition-colors hover:bg-raised" onClick={() => start({ type: "read", book_id: null })} disabled={working} style={toneVars(TONE.read)}>
              <span className="min-w-0 flex-1">
                <span className="label">{next.place ? "Carry on reading" : "Recommended for you"}</span>
                <span className="mt-0.5 block text-[17px] font-bold">{next.name}</span>
                <span className="text-[13px] text-muted">
                  {next.place ? `After ${next.place}` : whole[0]?.id === next.id ? "The easiest book to begin with: short sentences and common words." : "The next book on the path."}
                </span>
              </span>
              <span className="btn btn-primary flex-none">
                {next.place ? "Read on" : "Begin"} <ArrowRight size={16} />
              </span>
            </button>
          )}

          {data.reread_due && (
            <button className="card flex w-full items-center gap-4 px-5 py-4 text-left transition-colors hover:bg-raised" onClick={() => start({ type: "reread" })} disabled={working}>
              <span className="min-w-0 flex-1">
                <span className="label">Due to be read again</span>
                <span className="mt-0.5 block font-medium">The passage from {data.reread_due}</span>
                <span className="text-[13px] text-muted">A second reading a few days later is where fluency comes from. No questions this time.</span>
              </span>
              <ArrowRight size={18} className="flex-none text-faint" />
            </button>
          )}

          <Card left="The path" right="Easiest first">
            <p className="px-[22px] pb-1 pt-1 text-[13px] text-muted">
              The books are in order of difficulty, so each one prepares you for the next. You can read any of them at any time.
            </p>
            <dl className="mx-[22px] mb-2 mt-2 grid gap-x-6 gap-y-1.5 rounded-xl bg-raised px-4 py-3 text-[12.5px] sm:grid-cols-3">
              <div>
                <dt className="font-semibold">Begin / Read on</dt>
                <dd className="text-muted">A passage of a few sentences to read for meaning, then questions. You translate only what you did not follow. The questions get fewer while you keep answering them correctly. This is the usual way.</dd>
              </div>
              <div>
                <dt className="font-semibold">No questions</dt>
                <dd className="text-muted">One passage after another with nothing to answer, for as long as you like. For getting through more text once you are following it.</dd>
              </div>
              <div>
                <dt className="font-semibold">By sentence</dt>
                <dd className="text-muted">The same text one sentence at a time, each translated in full. Slower and stricter: for a book you want to work through closely.</dd>
              </div>
            </dl>
            <div>{whole.map((b, i) => row(b, i))}</div>
          </Card>

          {partial.length > 0 && (
            <Card left="Only partly available" right="A few sentences each">
              <div>{partial.map((b) => row(b, null))}</div>
            </Card>
          )}

          <p className="text-[12.5px] text-faint">
            Text and annotation: the PROIEL treebank of Jerome&rsquo;s Vulgate, which has no punctuation. The commas, stops and question marks shown are worked out from its syntax, so a question with no question word still ends in a full stop; they can be turned off in Settings. Hebrews and the shorter letters are only partly annotated.
          </p>
        </div>
      )}
    </div>
  );
}

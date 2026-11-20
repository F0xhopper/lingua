"use client";

import { useEffect, useState } from "react";
import { Card, ErrorNote, PageHeader, Skeleton } from "@/components/ui";
import { api, ApiError } from "@/lib/api";
import { AUTH_ENABLED } from "@/lib/config";
import { reloadTo, useReading } from "@/lib/hooks";
import { FONTS, READING_DEFAULT, SIZES, SPACINGS, WEIGHTS, type ReadingPrefs } from "@/lib/reading";
import { supabase } from "@/lib/supabase/client";
import { useResource, useTutor } from "@/lib/tutor";
import type { BooksView, SettingsView } from "@/lib/types";

function Choice<T extends string | number>({ value, options, onChange, label }: { value: T; options: { value: T; label: string }[]; onChange: (v: T) => void; label: string }) {
  return (
    <div className="inline-flex rounded-full bg-raised p-1" role="radiogroup" aria-label={label}>
      {options.map((o) => (
        <button
          key={String(o.value)}
          role="radio"
          aria-checked={o.value === value}
          className="h-8 rounded-full px-3.5 text-[13px] transition-colors"
          style={o.value === value ? { background: "var(--primary)", color: "var(--ink)" } : { color: "var(--muted)" }}
          onClick={() => onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export default function SettingsPage() {
  const { say, refresh } = useTutor();
  const settings = useResource<SettingsView>("/settings");
  const books = useResource<BooksView>("/books");
  const [email, setEmail] = useState<string | null>(null);
  const [restarting, setRestarting] = useState(false);
  const [erasing, setErasing] = useState(false);
  const [typed, setTyped] = useState("");
  const { reading, setReading } = useReading();

  useEffect(() => {
    void supabase()?.auth.getUser().then(({ data }) => setEmail(data.user?.email ?? null));
  }, []);

  const save = async (patch: Partial<SettingsView>) => {
    if (settings.data) settings.setData({ ...settings.data, ...patch });
    try {
      settings.setData(await api<SettingsView>("/settings", patch));
      await refresh();
      say("Saved.");
    } catch (e) {
      say(e instanceof ApiError ? e.message : "Could not save that.");
      void settings.reload();
    }
  };

  // The Latin changes at once on this device; the account remembers it for the others.
  const read = (patch: Partial<ReadingPrefs>) => {
    const next = { ...reading, ...patch };
    setReading(next);
    void save({ reading: next });
  };
  const options = <K extends string>(table: Record<K, { label: string }>) => (Object.keys(table) as K[]).map((value) => ({ value, label: table[value].label }));
  const isDefault = (Object.keys(READING_DEFAULT) as (keyof ReadingPrefs)[]).every((k) => reading[k] === READING_DEFAULT[k]);

  const setScope = async (items: { book_id: number; from: number; to: number }[]) => {
    try {
      const saved = await api<BooksView>("/scope", { items });
      books.setData(saved);
      say(`Sources: ${saved.label} (${saved.sentences.toLocaleString()} sentences).`);
    } catch (e) {
      say(e instanceof ApiError ? e.message : "Could not save that.");
    }
  };
  const selected = books.data?.books.filter((b) => b.selected) ?? [];
  const toggleBook = (id: number) => {
    const b = books.data!.books;
    // With nothing selected, everything is in use: choosing one book narrows to it.
    const now = selected.some((x) => x.id === id) ? selected.filter((x) => x.id !== id) : [...selected, b.find((x) => x.id === id)!];
    void setScope(now.map((x) => ({ book_id: x.id, from: x.from, to: x.to })));
  };
  const setRange = (id: number, from: number, to: number) =>
    void setScope(selected.map((x) => (x.id === id ? { book_id: id, from, to } : { book_id: x.id, from: x.from, to: x.to })));

  const restart = async () => {
    try {
      await api("/level/reset", {});
      setRestarting(false);
      await refresh();
      void settings.reload();
      say("Your level is back at the start of A1.");
    } catch (e) {
      say(e instanceof ApiError ? e.message : "Could not do that.");
    }
  };

  const erase = async () => {
    try {
      await api("/account/erase", {});
      reloadTo("/");
    } catch (e) {
      say(e instanceof ApiError ? e.message : "Could not erase.");
    }
  };

  if (settings.error) return <div className="page"><ErrorNote message={settings.error} retry={settings.reload} /></div>;
  if (!settings.data) return <div className="page"><div className="skeleton mb-6 h-8 w-40" aria-hidden /><Skeleton kind="settings" rows={5} /></div>;
  const s = settings.data;

  const line = (title: string, detail: string, control: React.ReactNode) => (
    <div className="row flex-wrap !py-4">
      <span className="min-w-[14rem] flex-1">
        <span className="block font-medium">{title}</span>
        <span className="block text-[13px] text-muted">{detail}</span>
      </span>
      {control}
    </div>
  );

  return (
    <div className="page rise">
      <PageHeader title="Settings" />

      <Card left="Practice" right={s.ai ? "" : "Self-rating only"}>
        <div>
          {line(
            "How you answer",
            s.answer_mode === "typed" ? "Type a translation and have it checked. Slower, and the strongest evidence." : "Read, reveal, and rate yourself. Fast enough for a phone.",
            <Choice label="How you answer" value={s.answer_mode} onChange={(v) => save({ answer_mode: v })} options={[{ value: "typed", label: "Typed" }, { value: "quick", label: "Quick" }]} />,
          )}
          {line(
            "Passages to read each day",
            "Reading is the main part of the day. Each passage is a few sentences in a row from your book.",
            <Choice label="Passages to read each day" value={s.passages_per_day} onChange={(v) => save({ passages_per_day: v })} options={[1, 2, 3, 4].map((n) => ({ value: n, label: String(n) }))} />,
          )}
          {line(
            "Sentences to translate each day",
            "A short check on accuracy beside the reading, drawn mostly from the book you are in.",
            <Choice label="Sentences to translate each day" value={s.practice_goal} onChange={(v) => save({ practice_goal: v })} options={[3, 5, 10, 15].map((n) => ({ value: n, label: String(n) }))} />,
          )}
          {line(
            "Sentences per drill or review",
            "How long a drill or a review session runs.",
            <Choice label="Sentences per drill or review" value={s.session_length} onChange={(v) => save({ session_length: v })} options={[5, 10, 15, 20].map((n) => ({ value: n, label: String(n) }))} />,
          )}
          {line(
            "Sentences per passage",
            "How much you read at a time under Read.",
            <Choice label="Sentences per passage" value={s.passage_length} onChange={(v) => save({ passage_length: v })} options={[4, 6, 8, 10].map((n) => ({ value: n, label: String(n) }))} />,
          )}
        </div>
      </Card>

      <Card left="Reading" right={isDefault ? "" : <button className="text-[12.5px] text-muted underline-offset-2 hover:underline" onClick={() => read(READING_DEFAULT)}>Reset</button>} className="mt-4">
        <div>
          <div className="px-[22px] pb-1 pt-1">
            <div className="leaf leaf-sm" aria-label="How the Latin will look">
              <p className="latin versal" lang="la">
                In principio erat Verbum et Verbum erat apud Deum et Deus erat Verbum
              </p>
              <p className="mt-2 text-[13px] text-muted">This is how the Latin looks everywhere in Lingua.</p>
            </div>
          </div>
          {line("Typeface", "Garamond is the bookish default. Sans is plainer and can be easier on a small screen.", <Choice label="Typeface" value={reading.font} onChange={(font) => read({ font })} options={options(FONTS)} />)}
          {line("Text size", "Only the Latin changes size; the rest of the app stays as it is.", <Choice label="Text size" value={reading.size} onChange={(size) => read({ size })} options={options(SIZES)} />)}
          {line("Line spacing", "More room between lines helps when you are picking words out one at a time.", <Choice label="Line spacing" value={reading.spacing} onChange={(spacing) => read({ spacing })} options={options(SPACINGS)} />)}
          {line("Weight", "A slightly heavier letter, for a dim screen or tired eyes.", <Choice label="Weight" value={reading.weight} onChange={(weight) => read({ weight })} options={options(WEIGHTS)} />)}
        </div>
      </Card>

      <Card left="Sources" right={books.data ? `${books.data.sentences.toLocaleString()} sentences` : ""} className="mt-4">
        <div className="card-body">
          <p className="text-[13px] text-muted">
            Practice and drills draw from: <span className="text-fg">{books.data?.label ?? "…"}</span>. Choose books to narrow it, and set chapter ranges on any you choose.
          </p>
          {books.error && <p className="mt-3 text-muted">{books.error}</p>}
          {books.data && (
            <>
              <div className="mt-4 flex flex-wrap gap-1.5">
                {books.data.books.map((b) => (
                  <button key={b.id} className="chip !h-7 transition-colors" aria-pressed={b.selected} onClick={() => toggleBook(b.id)} style={b.selected ? { background: "var(--primary)", color: "var(--ink)" } : undefined}>
                    {b.name}
                  </button>
                ))}
              </div>
              {selected.length > 0 && (
                <div className="mt-4 space-y-2">
                  {selected.map((b) => (
                    <div key={b.id} className="flex flex-wrap items-center gap-2 text-[13px]">
                      <span className="w-32 font-medium">{b.name}</span>
                      <span className="text-muted">chapters</span>
                      <select className="field !w-auto !py-1" value={b.from} onChange={(e) => setRange(b.id, Number(e.target.value), Math.max(Number(e.target.value), b.to))} aria-label={`${b.name}: first chapter`}>
                        {Array.from({ length: b.chapters }, (_, i) => i + 1).map((n) => (
                          <option key={n}>{n}</option>
                        ))}
                      </select>
                      <span className="text-muted">to</span>
                      <select className="field !w-auto !py-1" value={b.to} onChange={(e) => setRange(b.id, Math.min(b.from, Number(e.target.value)), Number(e.target.value))} aria-label={`${b.name}: last chapter`}>
                        {Array.from({ length: b.chapters }, (_, i) => i + 1).map((n) => (
                          <option key={n}>{n}</option>
                        ))}
                      </select>
                    </div>
                  ))}
                  <button className="btn btn-sm btn-quiet !px-0" onClick={() => setScope([])}>
                    Use the whole New Testament
                  </button>
                </div>
              )}
            </>
          )}
        </div>
      </Card>

      <Card left="Account" className="mt-4">
        <div>
          {line(
            email ?? "This device",
            AUTH_ENABLED ? "Your progress is stored against this account and follows you between devices." : "No sign-in is configured. Progress is kept in the local database.",
            AUTH_ENABLED ? (
              <button
                className="btn btn-sm"
                onClick={async () => {
                  await supabase()?.auth.signOut();
                  reloadTo("/login");
                }}
              >
                Sign out
              </button>
            ) : null,
          )}
          {line(
            "Start again from A1",
            `You are at ${s.cefr.band}. This puts your level back to the very start, with short simple sentences, and keeps your history and words.`,
            restarting ? (
              <span className="flex flex-wrap items-center gap-2">
                <button className="btn btn-sm btn-primary" onClick={restart}>
                  Yes, start again
                </button>
                <button className="btn btn-sm btn-quiet" onClick={() => setRestarting(false)}>
                  Cancel
                </button>
              </span>
            ) : (
              <button className="btn btn-sm" onClick={() => setRestarting(true)}>
                Start again…
              </button>
            ),
          )}
          {line(
            "Erase my progress",
            "Removes every attempt, word and setting, and starts again from the beginning. This cannot be undone.",
            erasing ? (
              <span className="flex flex-wrap items-center gap-2">
                <input className="field !w-28 !py-1.5" placeholder="type ERASE" value={typed} onChange={(e) => setTyped(e.target.value)} aria-label="Type ERASE to confirm" autoFocus />
                <button className="btn btn-sm btn-primary" disabled={typed !== "ERASE"} onClick={erase}>
                  Erase
                </button>
                <button className="btn btn-sm btn-quiet" onClick={() => (setErasing(false), setTyped(""))}>
                  Cancel
                </button>
              </span>
            ) : (
              <button className="btn btn-sm" onClick={() => setErasing(true)}>
                Erase…
              </button>
            ),
          )}
        </div>
      </Card>
    </div>
  );
}

"use client";

import { useRouter } from "next/navigation";
import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowRight, BookOpen, CornerDownLeft, Dumbbell, Moon, Play, Search } from "lucide-react";
import { api } from "@/lib/api";
import { useTheme } from "@/lib/hooks";
import { useTutor } from "@/lib/tutor";
import type { Action, BooksView, SkillsView } from "@/lib/types";

interface Item {
  label: string;
  hint: string;
  group: "Go to" | "Start" | "Read" | "Drill" | "Appearance";
  href?: string;
  action?: Action;
  run?: () => void;
  words?: string;
}

const ICON = { "Go to": ArrowRight, Start: Play, Read: BookOpen, Drill: Dumbbell, Appearance: Moon } as const;

const FIXED: Item[] = [
  { group: "Start", label: "Continue today’s plan", hint: "The next step", action: { type: "step" }, words: "begin next" },
  { group: "Start", label: "Read on", hint: "The next passage of your book", action: { type: "read", book_id: null }, words: "reading passage" },
  { group: "Start", label: "Translate", hint: "A short translation check", action: { type: "practise" }, words: "practise practice" },
  { group: "Start", label: "Review", hint: "Sentences and words that are due", action: { type: "review" }, words: "due" },
  { group: "Start", label: "Write Latin", hint: "English sentences to put into Latin", action: { type: "write" }, words: "compose composition english" },
  { group: "Start", label: "Ask the tutor", hint: "A Latin specialist who can see where you are", run: () => window.dispatchEvent(new CustomEvent("lingua:tutor")), words: "question help explain chat" },
  { group: "Start", label: "Forms warm-up", hint: "Eight quick questions", action: { type: "warmup" }, words: "case tense parse" },
  { group: "Go to", label: "Today", hint: "Plan and activity", href: "/", words: "home" },
  { group: "Go to", label: "Read", hint: "Books and your place in them", href: "/read" },
  { group: "Go to", label: "Practise", hint: "Translate, review, drill and write", href: "/practise", words: "drill skills pairs generate compose" },
  { group: "Go to", label: "Words", hint: "Everything in review", href: "/words", words: "vocabulary" },
  { group: "Go to", label: "Tutor", hint: "A longer conversation, on a page of its own", href: "/tutor", words: "ask question chat talk explain" },
  { group: "Go to", label: "Grammar", hint: "Tables of forms, and every construction explained", href: "/grammar", words: "reference paradigm declension conjugation table" },
  { group: "Go to", label: "Progress", hint: "Level, milestones and skills", href: "/progress", words: "stats" },
  { group: "Go to", label: "Settings", hint: "Answer mode, reading, reminders, sources, account", href: "/settings", words: "preferences font size text punctuation macrons audio reminder focus avoid" },
  { group: "Go to", label: "Keyboard shortcuts", hint: "Every key, listed", run: () => window.dispatchEvent(new CustomEvent("lingua:shortcuts")), words: "keys help hotkeys" },
];

/** A command palette: jump to a page, start a session, open a book or drill a skill or word. */
export function Palette({ open, onClose }: { open: boolean; onClose: () => void }) {
  const router = useRouter();
  const { act } = useTutor();
  const { theme, toggle } = useTheme();
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const [books, setBooks] = useState<BooksView | null>(null);
  const [skills, setSkills] = useState<SkillsView | null>(null);
  const list = useRef<HTMLDivElement>(null);

  // Books and skills are fetched the first time the palette opens.
  useEffect(() => {
    if (!open || books) return;
    void api<BooksView>("/books").then(setBooks).catch(() => {});
    void api<SkillsView>("/skills").then(setSkills).catch(() => {});
  }, [open, books]);

  const items = useMemo(() => {
    const all: Item[] = [...FIXED];
    for (const b of books?.books ?? [])
      all.push({ group: "Read", label: b.place ? `Read on in ${b.name}` : `Read ${b.name}`, hint: b.place ? `after ${b.place}` : `${b.chapters} chapters`, action: { type: "read", book_id: b.id } });
    for (const c of skills?.contrasts ?? []) if (c.count >= 4) all.push({ group: "Drill", label: c.name, hint: "Confusable pair", action: { type: "contrast", id: c.id } });
    for (const s of skills?.skills ?? []) if (s.tagged && (s.count ?? 0) > 0) all.push({ group: "Drill", label: s.name, hint: `${s.group} · ${s.status}`, action: { type: "drill", skill: s.id } });
    all.push({ group: "Appearance", label: theme === "dark" ? "Switch to light theme" : "Switch to dark theme", hint: "Appearance", run: toggle, words: "dark light mode" });
    const q = query.trim().toLowerCase();
    if (!q) return all.filter((i) => i.group !== "Drill" && i.group !== "Read").slice(0, 12);
    // Match on what an item is called, not on its description, so "abl" finds the ablative and not every "confusable" pair.
    const hits = all.filter((i) => `${i.label} ${i.words ?? ""}`.toLowerCase().includes(q));
    // Anything typed can also be drilled as a Latin word.
    if (/^[a-z]+$/i.test(query.trim())) hits.push({ group: "Drill", label: `Drill the word “${query.trim()}”`, hint: "Sentences containing it", action: { type: "word", text: query.trim() } });
    return hits.slice(0, 12);
  }, [books, skills, query, theme, toggle]);

  const active = Math.min(cursor, Math.max(0, items.length - 1));

  const close = () => {
    setQuery("");
    setCursor(0);
    onClose();
  };
  const choose = async (item: Item | undefined) => {
    if (!item) return;
    close();
    if (item.run) return item.run();
    if (item.href) return router.push(item.href);
    if (item.action) {
      const v = await act(item.action);
      if (v?.session || v?.passage) router.push("/session");
    }
  };

  useEffect(() => {
    list.current?.querySelector('[data-active="true"]')?.scrollIntoView({ block: "nearest" });
  }, [active]);

  if (!open) return null;
  return (
    <div className="scrim" onMouseDown={close} role="presentation">
      <div className="palette" role="dialog" aria-modal aria-label="Search and commands" onMouseDown={(e) => e.stopPropagation()}>
        <div className="flex items-center gap-3 border-b border-line px-4">
          <Search size={16} className="flex-none text-faint" />
          <input
            className="h-12 flex-1 bg-transparent text-[15px] outline-none placeholder:text-faint"
            placeholder="Jump to a page, a book, a skill or a Latin word"
            value={query}
            autoFocus
            role="combobox"
            aria-expanded
            aria-controls="palette-list"
            aria-label="Search and commands"
            onChange={(e) => {
              setQuery(e.target.value);
              setCursor(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setCursor(Math.min(items.length - 1, active + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setCursor(Math.max(0, active - 1));
              } else if (e.key === "Enter") {
                e.preventDefault();
                void choose(items[active]);
              } else if (e.key === "Escape") {
                e.preventDefault();
                close();
              }
            }}
          />
          <span className="kbd">esc</span>
        </div>
        <div ref={list} id="palette-list" role="listbox" className="min-h-0 flex-1 overflow-y-auto p-2">
          {items.length === 0 && <p className="px-3 py-6 text-center text-muted">Nothing matches “{query}”.</p>}
          {items.map((item, i) => {
            const Icon = ICON[item.group];
            const header = i === 0 || items[i - 1].group !== item.group;
            return (
              <div key={`${item.group}:${item.label}`}>
                {header && <div className="label px-3 pb-1 pt-2.5">{item.group}</div>}
                <button className="palette-item" role="option" aria-selected={i === active} data-active={i === active} onMouseEnter={() => setCursor(i)} onClick={() => choose(item)}>
                  <Icon size={15} strokeWidth={1.6} className="flex-none" />
                  <span className="min-w-0 flex-1 truncate text-[14px]">{item.label}</span>
                  <span className="hidden truncate text-[12px] text-faint sm:inline">{item.hint}</span>
                  {i === active && <CornerDownLeft size={13} className="flex-none text-faint" />}
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

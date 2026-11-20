"use client";

import { useEffect, useRef, useState, type ReactNode } from "react";

/** Three pulsing points with a line of text: the tutor is working. */
export function Working({ children }: { children: ReactNode }) {
  return (
    <div className="flex items-center gap-3 text-muted" role="status" aria-live="polite">
      <span className="flex gap-1">
        <span className="dot" />
        <span className="dot" />
        <span className="dot" />
      </span>
      <span>{children}</span>
    </div>
  );
}

export function PageHeader({ title, children }: { title: ReactNode; children?: ReactNode }) {
  return (
    <header className="mb-6">
      <h1 className="title">{title}</h1>
      {children && <p className="subtitle mt-1.5 max-w-[56ch]">{children}</p>}
    </header>
  );
}

/** A panel with an optional plain title and a quiet note on the right. */
export function Card({ left, right, children, className = "", id }: { left?: ReactNode; right?: ReactNode; children: ReactNode; className?: string; id?: string }) {
  return (
    <section className={`card ${className}`} id={id}>
      {(left || right) && (
        <div className="card-head">
          <span>{left}</span>
          <span>{right}</span>
        </div>
      )}
      {children}
    </section>
  );
}

/** A page heading in outline: the title and the line under it. */
function SkeletonHeader({ note = true }: { note?: boolean }) {
  return (
    <div className="mb-6">
      <div className="skeleton h-8 w-40" />
      {note && <div className="skeleton mt-3 h-3.5 w-[min(26rem,80%)]" />}
    </div>
  );
}

/** Rows of a list card in outline. The widths vary so it reads as text, not as a table. */
function SkeletonRows({ rows, control = true }: { rows: number; control?: boolean }) {
  return (
    <div className="card overflow-hidden">
      <div className="px-[22px] pb-1 pt-5">
        <span className="skeleton block h-3 w-24" />
      </div>
      {Array.from({ length: rows }).map((_, i) => (
        <div key={i} className="row">
          <span className="flex-1 space-y-2">
            <span className="skeleton block h-3.5" style={{ width: `${[38, 30, 44, 34, 40, 28][i % 6]}%`, animationDelay: `${i * 90}ms` }} />
            <span className="skeleton block h-2.5" style={{ width: `${[58, 66, 50, 62, 46, 54][i % 6]}%`, animationDelay: `${i * 90}ms` }} />
          </span>
          {control && <span className="skeleton h-7 w-16 !rounded-full" />}
        </div>
      ))}
    </div>
  );
}

/**
 * Placeholders in the shape of the page that is loading, so nothing jumps when it arrives:
 * each kind mirrors the layout of the page it stands in for.
 */
export function Skeleton({ kind = "list", rows = 4 }: { kind?: "list" | "today" | "session" | "read" | "settings" | "progress"; rows?: number }) {
  if (kind === "today")
    return (
      <div aria-hidden>
        <SkeletonHeader />
        {/* The next step: ring, two lines, button. */}
        <div className="card flex flex-wrap items-center gap-5 p-6">
          <div className="skeleton h-[84px] w-[84px] flex-none !rounded-full" />
          <div className="min-w-[12rem] flex-1 space-y-2.5">
            <div className="skeleton h-3 w-16" />
            <div className="skeleton h-5 w-48" />
            <div className="skeleton h-3 w-64 max-w-full" />
          </div>
          <div className="skeleton h-12 w-full !rounded-full sm:w-36" />
        </div>
        {/* Today's plan. */}
        <div className="card mt-4 p-3">
          <div className="px-3 pb-2 pt-2">
            <div className="skeleton h-3 w-24" />
          </div>
          {[0, 1].map((i) => (
            <div key={i} className="flex items-center gap-3.5 px-3 py-2.5">
              <div className="skeleton h-9 w-9 flex-none !rounded-xl" />
              <div className="flex-1 space-y-2">
                <div className="skeleton h-3.5" style={{ width: i ? "34%" : "42%" }} />
                <div className="skeleton h-2.5" style={{ width: i ? "56%" : "30%" }} />
              </div>
            </div>
          ))}
        </div>
        {/* Streak, level, due. */}
        <div className="mt-4 grid grid-cols-3 gap-4">
          {[0, 1, 2].map((i) => (
            <div key={i} className="card space-y-2.5 px-5 py-4">
              <div className="skeleton h-2.5 w-12" />
              <div className="skeleton h-7 w-10" />
              <div className="skeleton h-2.5 w-16" />
            </div>
          ))}
        </div>
        {/* A year of activity. */}
        <div className="card mt-4 p-[22px]">
          <div className="skeleton h-3 w-20" />
          <div className="skeleton mt-4 h-[112px]" />
        </div>
      </div>
    );
  if (kind === "session")
    return (
      <div aria-hidden>
        {/* Where you are, and how far through. */}
        <div className="mb-4 flex items-center justify-between">
          <div className="skeleton h-3.5 w-28" />
          <div className="skeleton h-3.5 w-10" />
        </div>
        <div className="skeleton mb-5 h-1.5 !rounded-full" />
        {/* The Latin on its leaf: the citation, then two lines of text. */}
        <div className="leaf">
          <div className="skeleton h-3 w-24" />
          <div className="skeleton mt-5 h-7 w-[92%]" />
          <div className="skeleton mt-3 h-7 w-[58%]" />
        </div>
        {rows > 1 && (
          <>
            {/* The answer box and its button. */}
            <div className="skeleton mt-5 h-[72px] !rounded-2xl" />
            <div className="mt-4 flex justify-end">
              <div className="skeleton h-10 w-24 !rounded-full" />
            </div>
          </>
        )}
      </div>
    );
  if (kind === "read")
    return (
      <div aria-hidden className="space-y-4">
        {/* The book to carry on with. */}
        <div className="card flex items-center gap-4 px-5 py-4">
          <div className="flex-1 space-y-2.5">
            <div className="skeleton h-2.5 w-28" />
            <div className="skeleton h-5 w-32" />
            <div className="skeleton h-3 w-72 max-w-full" />
          </div>
          <div className="skeleton h-10 w-24 flex-none !rounded-full" />
        </div>
        {/* The path through the books. */}
        <SkeletonRows rows={rows} />
      </div>
    );
  if (kind === "settings")
    return (
      <div aria-hidden className="space-y-4">
        <SkeletonRows rows={rows} />
        <SkeletonRows rows={3} />
      </div>
    );
  if (kind === "progress")
    return (
      <div aria-hidden>
        {/* The level, then the week in numbers, then the skills. */}
        <div className="card p-6">
          <div className="skeleton h-3 w-16" />
          <div className="skeleton mt-3 h-10 w-24" />
          <div className="skeleton mt-4 h-2 !rounded-full" />
          <div className="skeleton mt-3 h-3 w-72 max-w-full" />
        </div>
        <div className="mt-4 grid grid-cols-2 gap-4 sm:grid-cols-4">
          {[0, 1, 2, 3].map((i) => (
            <div key={i} className="card space-y-2.5 px-5 py-4">
              <div className="skeleton h-2.5 w-14" />
              <div className="skeleton h-7 w-12" />
            </div>
          ))}
        </div>
        <div className="mt-4">
          <SkeletonRows rows={rows} control={false} />
        </div>
      </div>
    );
  return (
    <div aria-hidden>
      <SkeletonRows rows={rows} />
    </div>
  );
}

export function ErrorNote({ message, retry }: { message: string; retry?: () => void }) {
  return (
    <div className="card card-body flex items-center justify-between gap-4" role="alert">
      <span className="text-muted">{message}</span>
      {retry && (
        <button className="btn btn-sm" onClick={retry}>
          Try again
        </button>
      )}
    </div>
  );
}

/** A quiet message with a Latin motto, for pages with nothing to show yet. */
export function Empty({ motto, meaning, children }: { motto: string; meaning: string; children?: ReactNode }) {
  return (
    <div className="card card-body py-12 text-center">
      <p className="text-[19px] font-semibold tracking-tight">{meaning}</p>
      <p className="serif mt-1 text-[17px] italic text-muted" lang="la">{motto}</p>
      {children && <div className="mx-auto mt-5 max-w-[46ch] text-muted">{children}</div>}
    </div>
  );
}

export function Stat({ label, value, note }: { label: string; value: ReactNode; note?: ReactNode }) {
  return (
    <div className="card px-5 py-4">
      <div className="label">{label}</div>
      <div className="num mt-1.5 text-[28px] font-semibold leading-none">{value}</div>
      {note && <div className="mt-1.5 text-[12.5px] text-muted">{note}</div>}
    </div>
  );
}

/** A number that counts up to its value when it appears. */
export function CountUp({ value, decimals = 0 }: { value: number; decimals?: number }) {
  const [shown, setShown] = useState(0);
  const from = useRef(0);
  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      from.current = value;
      const id = requestAnimationFrame(() => setShown(value));
      return () => cancelAnimationFrame(id);
    }
    const start = performance.now();
    const origin = from.current;
    let id = 0;
    const tick = (now: number) => {
      const t = Math.min(1, (now - start) / 600);
      const eased = 1 - Math.pow(1 - t, 3);
      const v = origin + (value - origin) * eased;
      from.current = v;
      setShown(v);
      if (t < 1) id = requestAnimationFrame(tick);
    };
    id = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(id);
  }, [value]);
  return <span className="num">{shown.toFixed(decimals)}</span>;
}

/** A ring that fills as today's plan is completed, with the streak inside it. */
export function Ring({ share, children, size = 92 }: { share: number; children: ReactNode; size?: number }) {
  const r = (size - 10) / 2;
  const c = 2 * Math.PI * r;
  const s = Math.max(0, Math.min(1, share));
  return (
    <span className="relative inline-flex flex-none items-center justify-center" style={{ width: size, height: size }}>
      <svg width={size} height={size} className="absolute inset-0 -rotate-90" aria-hidden>
        <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="var(--raised)" strokeWidth="7" />
        <circle
          cx={size / 2}
          cy={size / 2}
          r={r}
          fill="none"
          stroke="var(--tone-line, var(--primary))"
          strokeWidth="7"
          strokeLinecap="round"
          strokeDasharray={c}
          strokeDashoffset={c * (1 - s)}
          style={{ transition: "stroke-dashoffset 0.8s var(--ease)" }}
        />
      </svg>
      <span className="relative text-center">{children}</span>
    </span>
  );
}

/** The key that triggers a button, shown inside it on devices with a keyboard. */
export function Key({ children = "↵" }: { children?: ReactNode }) {
  return (
    <span className="kbd" aria-hidden>
      {children}
    </span>
  );
}

export function Meter({ value }: { value: number }) {
  return (
    <div className="meter" role="progressbar" aria-valuenow={Math.round(value * 100)} aria-valuemin={0} aria-valuemax={100}>
      <span style={{ width: `${Math.max(0, Math.min(1, value)) * 100}%` }} />
    </div>
  );
}

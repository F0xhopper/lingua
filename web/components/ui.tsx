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
export function Card({ left, right, children, className = "" }: { left?: ReactNode; right?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`card ${className}`}>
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

/** Placeholders in the shape of what is loading, so the page does not jump when it arrives. */
export function Skeleton({ kind = "list", rows = 4 }: { kind?: "list" | "today" | "session"; rows?: number }) {
  if (kind === "today")
    return (
      <div aria-hidden>
        <div className="skeleton mb-2 h-3 w-40" />
        <div className="skeleton mb-8 h-9 w-32" />
        <div className="grid gap-4 lg:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)]">
          <div className="skeleton h-64" />
          <div className="skeleton h-64" />
        </div>
        <div className="skeleton mt-4 h-24" />
      </div>
    );
  if (kind === "session")
    return (
      <div aria-hidden>
        <div className="skeleton mb-6 h-4" />
        <div className="skeleton h-40" />
        <div className="skeleton mt-6 h-24" />
      </div>
    );
  return (
    <div className="card overflow-hidden" aria-hidden>
      <div className="px-[22px] pb-1 pt-5">
        <span className="skeleton block h-3 w-24" />
      </div>
      {Array.from({ length: rows }).map((_, i) => (
        <div key={i} className="row">
          <span className="flex-1 space-y-2">
            <span className="skeleton block h-3.5" style={{ width: `${38 - i * 4}%` }} />
            <span className="skeleton block h-2.5" style={{ width: `${58 - i * 6}%` }} />
          </span>
          <span className="skeleton h-7 w-16 !rounded-full" />
        </div>
      ))}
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
          stroke="var(--tone, var(--primary))"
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

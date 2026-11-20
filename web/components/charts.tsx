"use client";

import { useState } from "react";

/**
 * One measure over the last weeks, as thin bars: a single series, so the title names it
 * and no legend is needed. Pointing at a bar (or focusing it) says what it stands for.
 */
export function WeekBars({ title, values, unit, tone }: { title: string; values: number[]; unit: string; tone: string }) {
  const [at, setAt] = useState<number | null>(null);
  const max = Math.max(1, ...values);
  const total = values.reduce((a, b) => a + b, 0);
  const label = (i: number) => {
    const back = values.length - 1 - i;
    return back === 0 ? "this week" : back === 1 ? "last week" : `${back} weeks ago`;
  };
  const shown = at ?? values.length - 1;
  return (
    <figure>
      <figcaption className="flex items-baseline justify-between gap-3">
        <span className="label">{title}</span>
        <span className="text-[12.5px] text-muted" aria-live="polite">
          <span className="num font-semibold text-fg">{values[shown]}</span> {values[shown] === 1 ? unit : `${unit}s`} {label(shown)}
        </span>
      </figcaption>
      <div className="mt-3 flex h-20 items-end gap-[2px] border-b border-line" role="img" aria-label={`${title}: ${total} in the last ${values.length} weeks, ${values[values.length - 1]} this week`} onMouseLeave={() => setAt(null)}>
        {values.map((v, i) => (
          <button
            key={i}
            type="button"
            tabIndex={-1}
            className="flex h-full flex-1 items-end"
            onMouseEnter={() => setAt(i)}
            onFocus={() => setAt(i)}
            onBlur={() => setAt(null)}
            aria-label={`${v} ${label(i)}`}
          >
            <span
              className="block w-full rounded-t-[4px] transition-opacity"
              style={{ height: v === 0 ? 2 : `${Math.max(6, (v / max) * 100)}%`, background: v === 0 ? "var(--line)" : tone, opacity: at === null || at === i ? 1 : 0.45 }}
            />
          </button>
        ))}
      </div>
      <div className="mt-1.5 flex justify-between text-[11.5px] text-faint">
        <span>{values.length} weeks ago</span>
        <span>this week</span>
      </div>
    </figure>
  );
}

/** A value on each day the app was opened, as a line from the first day to today. */
export function Trend({ title, points, tone, unit }: { title: string; points: { day: number; value: number }[]; tone: string; unit: string }) {
  const [at, setAt] = useState<number | null>(null);
  if (points.length < 2)
    return (
      <figure>
        <figcaption className="label">{title}</figcaption>
        <p className="mt-3 text-[13px] text-muted">
          <span className="num text-[22px] font-bold text-fg">{points[0]?.value ?? 0}</span> {unit} today. This is noted once a day from now on; the line appears tomorrow.
        </p>
      </figure>
    );
  const [w, h, pad] = [320, 80, 6];
  const d0 = points[0].day;
  const span = Math.max(1, points[points.length - 1].day - d0);
  const lo = Math.min(...points.map((p) => p.value));
  const hi = Math.max(...points.map((p) => p.value));
  const range = Math.max(1, hi - lo);
  const x = (p: { day: number }) => pad + ((p.day - d0) / span) * (w - 2 * pad);
  const y = (p: { value: number }) => h - pad - ((p.value - lo) / range) * (h - 2 * pad);
  const first = points[0];
  const last = points[points.length - 1];
  const shown = at === null ? last : points[at];
  const ago = last.day - shown.day;
  return (
    <figure>
      <figcaption className="flex items-baseline justify-between gap-3">
        <span className="label">{title}</span>
        <span className="text-[12.5px] text-muted" aria-live="polite">
          <span className="num font-semibold text-fg">{shown.value}</span> {unit} {ago === 0 ? "today" : ago === 1 ? "yesterday" : `${ago} days ago`}
        </span>
      </figcaption>
      <svg
        viewBox={`0 0 ${w} ${h}`}
        className="mt-3 h-20 w-full overflow-visible"
        preserveAspectRatio="none"
        role="img"
        aria-label={`${title}: from ${first.value} to ${last.value} over ${span} days`}
        onMouseLeave={() => setAt(null)}
        onMouseMove={(e) => {
          // The nearest noted day to the pointer.
          const box = e.currentTarget.getBoundingClientRect();
          const px = ((e.clientX - box.left) / box.width) * w;
          let best = 0;
          points.forEach((p, i) => {
            if (Math.abs(x(p) - px) < Math.abs(x(points[best]) - px)) best = i;
          });
          setAt(best);
        }}
      >
        <line x1={pad} x2={w - pad} y1={h - 1} y2={h - 1} stroke="var(--line)" vectorEffect="non-scaling-stroke" />
        <polyline points={points.map((p) => `${x(p)},${y(p)}`).join(" ")} fill="none" stroke={tone} strokeWidth="2" strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
        {at !== null && <line x1={x(shown)} x2={x(shown)} y1={pad} y2={h - 1} stroke="var(--line-strong)" vectorEffect="non-scaling-stroke" />}
      </svg>
      <div className="mt-1.5 flex justify-between text-[11.5px] text-faint">
        <span>
          {first.value} {span === 1 ? "yesterday" : `${span} days ago`}
        </span>
        <span>{last.value} today</span>
      </div>
    </figure>
  );
}

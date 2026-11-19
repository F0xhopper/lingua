"use client";

import { useEffect, useRef, useState } from "react";
import { describe, grid, monthLabels } from "@/lib/activity";

/** A year of activity, a square for each day, in the manner of a contributions chart. */
export function Heatmap({ activity, today, total }: { activity: [number, number][]; today: number; total: number }) {
  const box = useRef<HTMLDivElement>(null);
  const [weeks, setWeeks] = useState(53);
  const [cell, setCell] = useState(11);
  const [hover, setHover] = useState<string | null>(null);

  // Show as many weeks as fit, up to a year.
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const fit = () => {
      const room = el.clientWidth - 34;
      const n = Math.max(12, Math.min(53, Math.floor(room / 14)));
      setWeeks(n);
      // With a full year showing, let the squares grow to fill the width.
      setCell(Math.max(11, Math.min(16, Math.floor(room / n) - 3)));
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const cells = grid(activity, today, weeks);
  const months = monthLabels(cells);
  const shown = cells.flat().reduce((n, c) => n + c.count, 0);

  return (
    <div ref={box} style={{ ["--cell" as string]: `${cell}px` }}>
      <div className="flex gap-[3px] pl-[34px] text-[11px] text-faint" aria-hidden>
        {cells.map((_, i) => (
          <span key={i} className="w-[var(--cell)] flex-none overflow-visible whitespace-nowrap">
            {months.find((m) => m.column === i)?.label ?? ""}
          </span>
        ))}
      </div>
      <div className="mt-1.5 flex gap-[3px]">
        <div className="flex w-[31px] flex-none flex-col gap-[3px] text-[10.5px] leading-[var(--cell)] text-faint" aria-hidden>
          {["Mon", "", "Wed", "", "Fri", "", ""].map((d, i) => (
            <span key={i} className="h-[var(--cell)]">
              {d}
            </span>
          ))}
        </div>
        <div className="flex gap-[3px]" role="img" aria-label={`${shown} sentences in the weeks shown`}>
          {cells.map((col, i) => (
            <div key={i} className="flex flex-col gap-[3px]">
              {col.map((c) => (
                <span
                  key={c.day}
                  className="heat"
                  data-level={c.level}
                  data-future={c.future}
                  title={c.future ? undefined : describe(c)}
                  onMouseEnter={() => !c.future && setHover(describe(c))}
                  onMouseLeave={() => setHover(null)}
                />
              ))}
            </div>
          ))}
        </div>
      </div>
      <div className="mt-3 flex flex-wrap items-center justify-between gap-2 text-[12px] text-muted">
        <span>{hover ?? `${total.toLocaleString()} sentence${total === 1 ? "" : "s"} in the past year`}</span>
        <span className="flex items-center gap-1.5 text-faint">
          Less
          {[0, 1, 2, 3, 4].map((l) => (
            <span key={l} className="heat" data-level={l} />
          ))}
          More
        </span>
      </div>
    </div>
  );
}

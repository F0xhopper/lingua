/** One square of the activity chart. `day` is a day number on the learner's clock (days since 1970). */
export interface Cell {
  day: number;
  count: number;
  level: 0 | 1 | 2 | 3 | 4;
  future: boolean;
}

/** How dark a square is, relative to the busiest day. */
export function levelFor(count: number, max: number): Cell["level"] {
  if (count <= 0) return 0;
  if (max <= 4) return Math.min(4, count) as Cell["level"];
  const share = count / max;
  if (share > 0.75) return 4;
  if (share > 0.5) return 3;
  if (share > 0.25) return 2;
  return 1;
}

/** Day of the week of a day number, Monday = 0. (Day 0, 1 January 1970, was a Thursday.) */
export function weekday(day: number): number {
  return (((day + 3) % 7) + 7) % 7;
}

/**
 * The chart as columns of weeks, Monday first, ending with the week that holds today.
 * Days after today are marked as future so they can be left blank.
 */
export function grid(activity: [number, number][], today: number, weeks: number): Cell[][] {
  const counts = new Map(activity);
  const end = today + (6 - weekday(today));
  const start = end - weeks * 7 + 1;
  let max = 0;
  for (let d = start; d <= today; d++) max = Math.max(max, counts.get(d) ?? 0);
  const out: Cell[][] = [];
  for (let w = 0; w < weeks; w++) {
    const col: Cell[] = [];
    for (let i = 0; i < 7; i++) {
      const day = start + w * 7 + i;
      const count = counts.get(day) ?? 0;
      col.push({ day, count, level: levelFor(count, max), future: day > today });
    }
    out.push(col);
  }
  return out;
}

/** The calendar date of a day number. */
export function dateOf(day: number): Date {
  return new Date(day * 86_400_000);
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** Month labels for the chart: the column where each month first appears. */
export function monthLabels(cells: Cell[][]): { column: number; label: string }[] {
  const out: { column: number; label: string }[] = [];
  let last = -1;
  cells.forEach((col, i) => {
    const m = dateOf(col[0].day).getUTCMonth();
    if (m !== last) {
      const prev = out[out.length - 1];
      if (prev && i - prev.column < 3) {
        // Too close to the previous label: a sliver of a month at the left edge gives way.
        if (prev.column === 0) out[out.length - 1] = { column: i, label: MONTHS[m] };
      } else {
        out.push({ column: i, label: MONTHS[m] });
      }
      last = m;
    }
  });
  return out;
}

/** "3 sentences on 19 Nov 2026". */
export function describe(cell: Cell): string {
  const d = dateOf(cell.day);
  const when = `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
  if (cell.count === 0) return `Nothing on ${when}`;
  return `${cell.count} sentence${cell.count === 1 ? "" : "s"} on ${when}`;
}

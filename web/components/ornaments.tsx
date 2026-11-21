import type { SVGProps } from "react";

/** The small marks used around the app. All take the current text colour unless noted. */

type P = SVGProps<SVGSVGElement> & { size?: number };

function base({ size = 16, ...rest }: P): SVGProps<SVGSVGElement> {
  return { width: size, height: size, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: 1.5, strokeLinecap: "round", strokeLinejoin: "round", "aria-hidden": true, ...rest };
}

/** The rays of the sun in the mark: twelve flat-ended wedges, long and short by turns. */
const SUN_RAYS =
  "M30.36 17.59L27.12 1.89L36.88 1.89L33.64 17.59ZM37.78 18.70L41.10 9.25L47.15 12.75L40.62 20.34ZM43.66 23.38L55.64 12.72L60.51 21.17L45.30 26.22ZM46.41 30.36L56.25 28.51L56.25 35.49L46.41 33.64ZM45.30 37.78L60.51 42.83L55.64 51.28L43.66 40.62ZM40.62 43.66L47.15 51.25L41.10 54.75L37.78 45.30ZM33.64 46.41L36.88 62.11L27.12 62.11L30.36 46.41ZM26.22 45.30L22.90 54.75L16.85 51.25L23.38 43.66ZM20.34 40.62L8.36 51.28L3.49 42.83L18.70 37.78ZM17.59 33.64L7.75 35.49L7.75 28.51L17.59 30.36ZM18.70 26.22L3.49 21.17L8.36 12.72L20.34 23.38ZM23.38 20.34L16.85 12.75L22.90 9.25L26.22 18.70Z";

/** The Lingua mark: a sun, after the one St Thomas Aquinas wears, in gold with no tile behind it. */
export function Logo({ size = 36 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" className="flex-none" aria-hidden>
      <path d={SUN_RAYS} fill="var(--accent)" stroke="var(--accent)" strokeWidth="1" strokeLinejoin="round" />
      <circle cx="32" cy="32" r="9.8" fill="var(--accent)" />
    </svg>
  );
}

/** The pilcrow, marking a citation. */
export function Pilcrow(p: P) {
  return (
    <svg {...base(p)}>
      <path d="M14 4v16M18 4v16M18 4H10a4.5 4.5 0 0 0 0 9h4" />
    </svg>
  );
}

/** A quill. */
export function Quill(p: P) {
  return (
    <svg {...base(p)}>
      <path d="M20 4c-7 0-12 4.5-13 12l-2 4M7 16c5 0 9-3 11-8M9 12h5" />
    </svg>
  );
}

/**
 * Noctua, the tutor: Minerva's owl. A face on a tile, small enough for a button and plain
 * enough to sit beside text. `mood` changes the face: calm, glad (wide eyes and warm cheeks) or
 * thinking (looking up and aside). `round` sets it in a circle, to sit inside a pill.
 */
export function Owl({ size = 28, round = false, mood = "calm" }: { size?: number; round?: boolean; mood?: "calm" | "glad" | "thinking" }) {
  const look = mood === "thinking" ? { dx: 2.2, dy: -2.4 } : { dx: 0, dy: 0 };
  const glad = mood === "glad";
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" className="flex-none" aria-hidden>
      <rect width="64" height="64" rx={round ? 32 : 20} fill="var(--vellum)" />
      {/* Ear tufts. */}
      <path d="M11 21L14 8l11 8zM53 21L50 8l-11 8z" fill="var(--ink)" stroke="var(--ink)" strokeWidth="2" strokeLinejoin="round" />
      <circle cx="22" cy="33" r="10" fill="var(--ink)" />
      <circle cx="42" cy="33" r="10" fill="var(--ink)" />
      <circle cx="22" cy="33" r="6.2" fill="var(--vellum)" />
      <circle cx="42" cy="33" r="6.2" fill="var(--vellum)" />
      <circle cx={22 + look.dx} cy={33 + look.dy} r={glad ? 4.2 : 3.2} fill="var(--ink)" />
      <circle cx={42 + look.dx} cy={33 + look.dy} r={glad ? 4.2 : 3.2} fill="var(--ink)" />
      {/* Glad: wide eyes and warm cheeks. */}
      {glad && (
        <>
          <circle cx="11.5" cy="46" r="3.4" fill="var(--accent)" opacity="0.7" />
          <circle cx="52.5" cy="46" r="3.4" fill="var(--accent)" opacity="0.7" />
        </>
      )}
      <path d="M32 41l-4 6h8z" fill="var(--accent)" stroke="var(--ink)" strokeWidth="1.6" strokeLinejoin="round" />
    </svg>
  );
}

/** How a skill stands, as a phase of the moon: empty, quarter, half, full; a ring for rusty. */
export function StatusMark({ status, size = 12 }: { status: string; size?: number }) {
  const r = 5;
  const common = { width: size, height: size, viewBox: "0 0 12 12", "aria-hidden": true } as const;
  if (status === "strong") return <svg {...common}><circle cx="6" cy="6" r={r} fill="currentColor" /></svg>;
  if (status === "shaky") return <svg {...common}><circle cx="6" cy="6" r={r - 0.5} fill="none" stroke="currentColor" /><path d="M6 1a5 5 0 0 1 0 10z" fill="currentColor" /></svg>;
  if (status === "weak") return <svg {...common}><circle cx="6" cy="6" r={r - 0.5} fill="none" stroke="currentColor" /><path d="M6 1a5 5 0 0 1 5 5H6z" fill="currentColor" /></svg>;
  if (status === "rusty") return <svg {...common}><circle cx="6" cy="6" r={r - 0.5} fill="none" stroke="currentColor" strokeDasharray="2 1.6" /><circle cx="6" cy="6" r="1.6" fill="currentColor" /></svg>;
  return <svg {...common}><circle cx="6" cy="6" r={r - 0.5} fill="none" stroke="currentColor" opacity="0.5" /></svg>;
}

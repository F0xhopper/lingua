import type { SVGProps } from "react";

/** The small marks used around the app. All take the current text colour unless noted. */

type P = SVGProps<SVGSVGElement> & { size?: number };

function base({ size = 16, ...rest }: P): SVGProps<SVGSVGElement> {
  return { width: size, height: size, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: 1.5, strokeLinecap: "round", strokeLinejoin: "round", "aria-hidden": true, ...rest };
}

/** The Lingua mark: an L on a tile in the main colour. */
export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" aria-hidden>
      <rect width="64" height="64" rx="19" fill="var(--primary)" />
      <path d="M23 16h9v25h13v7H23z" fill="var(--ink)" />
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

/** The tutor's mark: lines of text with a note beside them. */
export function TutorMark({ size = 28 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" aria-hidden>
      <rect width="64" height="64" rx="20" fill="var(--peri)" />
      <path d="M17 25h18M17 34h18M17 43h11" fill="none" stroke="var(--ink)" strokeWidth="4" strokeLinecap="round" />
      <circle cx="45" cy="25" r="5" fill="var(--ink)" />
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

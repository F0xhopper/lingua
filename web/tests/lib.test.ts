import { describe, expect, it } from "vitest";
import { dateOf, describe as describeCell, grid, levelFor, monthLabels, weekday } from "@/lib/activity";
import { messageFor } from "@/lib/api";
import { percent, plural, relativeDay } from "@/lib/format";
import { FONTS, parseReading, READING_DEFAULT, READING_KEY, readingScript, readingVars, SIZES, SPACINGS, WEIGHTS, type ReadingPrefs } from "@/lib/reading";
import { greeting, latinDay, roman, romanDate } from "@/lib/roman";

describe("roman numerals", () => {
  it("writes the usual cases", () => {
    expect([1, 4, 9, 14, 40, 90, 400, 1994, 2026, 3999].map(roman)).toEqual(["I", "IV", "IX", "XIV", "XL", "XC", "CD", "MCMXCIV", "MMXXVI", "MMMCMXCIX"]);
  });
  it("falls back to digits outside the range", () => {
    expect(roman(0)).toBe("0");
    expect(roman(4000)).toBe("4000");
    expect(roman(2.5)).toBe("2.5");
    expect(roman(-3)).toBe("-3");
  });
  it("formats a date and names the day", () => {
    const d = new Date(2026, 10, 19, 15);
    expect(romanDate(d)).toBe("XIX · XI · MMXXVI");
    expect(latinDay(d)).toBe("dies Iovis, November");
    expect(greeting(d)).toBe("Ave");
    expect(greeting(new Date(2026, 0, 1, 8))).toBe("Salve");
    expect(greeting(new Date(2026, 0, 1, 21))).toBe("Bonum vesperum");
    expect(greeting(new Date(2026, 0, 1, 2))).toBe("Bona nocte");
  });
});

describe("activity chart", () => {
  // 19 November 2026 is a Thursday.
  const today = Math.floor(Date.UTC(2026, 10, 19) / 86_400_000);

  it("knows the day of the week", () => {
    expect(weekday(0)).toBe(3); // 1 January 1970, a Thursday
    expect(weekday(today)).toBe(3);
    expect(weekday(today + 4)).toBe(0); // the Monday after
    expect(weekday(-1)).toBe(2); // works before the epoch too
  });

  it("lays out whole weeks ending with the week of today", () => {
    const cells = grid([[today, 3], [today - 1, 1], [today - 400, 9]], today, 53);
    expect(cells).toHaveLength(53);
    expect(cells.every((c) => c.length === 7)).toBe(true);
    const last = cells[52];
    expect(last.map((c) => weekday(c.day))).toEqual([0, 1, 2, 3, 4, 5, 6]);
    expect(last[3]).toMatchObject({ day: today, count: 3, future: false });
    expect(last[2].count).toBe(1);
    expect(last.slice(4).every((c) => c.future)).toBe(true);
    // A day outside the window is not counted.
    expect(cells.flat().reduce((n, c) => n + c.count, 0)).toBe(4);
    // Days are consecutive across the whole grid.
    const days = cells.flat().map((c) => c.day);
    expect(days.every((d, i) => i === 0 || d === days[i - 1] + 1)).toBe(true);
  });

  it("shades relative to the busiest day", () => {
    expect(levelFor(0, 10)).toBe(0);
    expect(levelFor(1, 2)).toBe(1);
    expect(levelFor(4, 4)).toBe(4);
    expect(levelFor(9, 3)).toBe(4);
    expect([1, 6, 11, 20].map((n) => levelFor(n, 20))).toEqual([1, 2, 3, 4]);
    const cells = grid([[today, 20], [today - 1, 1]], today, 12).flat();
    expect(cells.find((c) => c.day === today)?.level).toBe(4);
    expect(cells.find((c) => c.day === today - 1)?.level).toBe(1);
  });

  it("labels months without crowding", () => {
    const labels = monthLabels(grid([], today, 53));
    expect(labels.length).toBeGreaterThanOrEqual(11);
    expect(labels.at(-1)?.label).toBe("Nov");
    expect(labels.every((l, i) => i === 0 || l.column - labels[i - 1].column >= 3)).toBe(true);
  });

  it("describes a square", () => {
    expect(dateOf(today).toISOString().slice(0, 10)).toBe("2026-11-19");
    expect(describeCell({ day: today, count: 3, level: 2, future: false })).toBe("3 sentences on 19 Nov 2026");
    expect(describeCell({ day: today, count: 1, level: 1, future: false })).toBe("1 sentence on 19 Nov 2026");
    expect(describeCell({ day: today, count: 0, level: 0, future: false })).toBe("Nothing on 19 Nov 2026");
  });
});

describe("formatting", () => {
  it("says when a word is due", () => {
    const now = 1_000_000;
    expect(relativeDay(now - 10, now)).toBe("due now");
    expect(relativeDay(now - 3 * 86_400, now)).toBe("due 3 days ago");
    expect(relativeDay(now + 86_400, now)).toBe("tomorrow");
    expect(relativeDay(now + 5 * 86_400, now)).toBe("in 5 days");
    expect(relativeDay(now + 90 * 86_400, now)).toBe("in 3 months");
  });
  it("counts and rounds", () => {
    expect(plural(1, "word")).toBe("1 word");
    expect(plural(0, "word")).toBe("0 words");
    expect(percent(0.794)).toBe("79%");
  });
  it("prefers the server's message for an error", () => {
    expect(messageFor(429, "Today's allowance is used up.")).toBe("Today's allowance is used up.");
    expect(messageFor(502)).toMatch(/not answering/);
    expect(messageFor(500)).toMatch(/went wrong/);
  });
});

describe("reading preferences", () => {
  it("falls back to the default for anything that was never offered", () => {
    expect(parseReading(null)).toEqual(READING_DEFAULT);
    expect(parseReading("large")).toEqual(READING_DEFAULT);
    expect(parseReading({ font: "comic", size: "xl", spacing: 3, weight: "medium" })).toEqual({ ...READING_DEFAULT, size: "xl", weight: "medium" });
    // What was saved before a choice existed gets the default for it: punctuation on, long marks and audio off.
    expect(parseReading({ font: "lora", size: "s", spacing: "tight", weight: "regular" })).toEqual({ font: "lora", size: "s", spacing: "tight", weight: "regular", punctuation: "on", macrons: "off", audio: "off" });
    expect(parseReading({ punctuation: "off", macrons: "on", audio: "loud" })).toMatchObject({ punctuation: "off", macrons: "on", audio: "off" });
    // A name that exists on every object is not a choice.
    expect(parseReading({ font: "toString", size: "constructor" })).toEqual(READING_DEFAULT);
  });

  it("sets the Latin through four variables, evening out the faces", () => {
    expect(readingVars(READING_DEFAULT)).toMatchObject({ "--reading-scale": "1", "--reading-leading": "1.5", "--reading-weight": "400" });
    const sans = readingVars({ ...READING_DEFAULT, font: "sans", size: "xl", spacing: "loose", weight: "medium" });
    expect(sans["--reading-font"]).toContain("--font-manrope");
    expect(sans["--reading-scale"]).toBe("1.135");
    expect(sans["--reading-leading"]).toBe("1.78");
    expect(sans["--reading-weight"]).toBe("500");
  });

  it("the script that runs before paint agrees with the app for every combination", () => {
    const run = (stored: string | null) => {
      const set: Record<string, string> = {};
      const env = {
        localStorage: { getItem: (k: string) => (k === READING_KEY ? stored : null) },
        document: { documentElement: { style: { setProperty: (k: string, v: string) => (set[k] = v) } } },
      };
      new Function("localStorage", "document", readingScript)(env.localStorage, env.document);
      return set;
    };
    for (const font of Object.keys(FONTS))
      for (const size of Object.keys(SIZES))
        for (const spacing of Object.keys(SPACINGS))
          for (const weight of Object.keys(WEIGHTS)) {
            const p = { font, size, spacing, weight } as ReadingPrefs;
            expect(run(JSON.stringify(p))).toEqual(readingVars(p));
          }
    // Nothing stored, or something broken: the default, and never an error.
    expect(run(null)).toEqual(readingVars(READING_DEFAULT));
    expect(run("{not json")).toEqual({});
    expect(run(JSON.stringify({ font: "comic", size: 9 }))).toEqual(readingVars(READING_DEFAULT));
    expect(run(JSON.stringify({ font: "toString", size: "constructor", spacing: "valueOf", weight: "hasOwnProperty" }))).toEqual(readingVars(READING_DEFAULT));
  });
});

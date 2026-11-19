const NUMERALS: [number, string][] = [
  [1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"],
  [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"],
];

/** A whole number from 1 to 3999 in Roman numerals; anything else comes back as digits. */
export function roman(n: number): string {
  if (!Number.isInteger(n) || n < 1 || n > 3999) return String(n);
  let out = "";
  for (const [value, mark] of NUMERALS) {
    while (n >= value) {
      out += mark;
      n -= value;
    }
  }
  return out;
}

/** A date as day, month and year in Roman numerals: XIX · XI · MMXXVI. */
export function romanDate(d: Date): string {
  return `${roman(d.getDate())} · ${roman(d.getMonth() + 1)} · ${roman(d.getFullYear())}`;
}

const MONTHS = ["Ianuarius", "Februarius", "Martius", "Aprilis", "Maius", "Iunius", "Iulius", "Augustus", "September", "October", "November", "December"];
const DAYS = ["dies Solis", "dies Lunae", "dies Martis", "dies Mercurii", "dies Iovis", "dies Veneris", "dies Saturni"];

/** The weekday and month in Latin: "dies Iovis, November". */
export function latinDay(d: Date): string {
  return `${DAYS[d.getDay()]}, ${MONTHS[d.getMonth()]}`;
}

/** A greeting for the hour. */
export function greeting(d: Date): string {
  const h = d.getHours();
  if (h < 5) return "Bona nocte";
  if (h < 12) return "Salve";
  if (h < 18) return "Ave";
  return "Bonum vesperum";
}

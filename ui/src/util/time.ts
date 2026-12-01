// Formatage et saisie des heures et durées (minutes entières).

export const DAY_NAMES = ["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche"];

export function fmtTime(t: number): string {
  const h = Math.floor(t / 60);
  const m = t % 60;
  return `${String(h).padStart(2, "0")}h${String(m).padStart(2, "0")}`;
}

export function fmtDuration(d: number): string {
  const h = Math.floor(d / 60);
  const m = d % 60;
  if (h === 0 && m === 0) return "0h";
  if (h === 0) return `${m} min`;
  if (m === 0) return `${h}h`;
  return `${h}h${String(m).padStart(2, "0")}`;
}

export function fmtRange(start: number, end: number): string {
  return `${fmtTime(start)}–${fmtTime(end)}`;
}

/** Lit « 4h30 », « 4:30 », « 4h », « 4,5 », « 30 min », « 90 » (minutes si > 12) ; null si invalide. */
export function parseDuration(input: string): number | null {
  const s = input.trim().toLowerCase().replace(/\s+/g, "");
  if (s === "" || s === "—" || s === "-") return null;
  let m = s.match(/^(\d{1,2})[h:](\d{1,2})?$/);
  if (m) return Number(m[1]) * 60 + (m[2] ? Number(m[2]) : 0);
  m = s.match(/^(\d{1,3})min$/);
  if (m) return Number(m[1]);
  m = s.match(/^(\d{1,2})[,.](\d)$/);
  if (m) return Math.round((Number(m[1]) + Number(m[2]) / 10) * 60);
  m = s.match(/^(\d{1,3})$/);
  if (m) {
    const n = Number(m[1]);
    return n <= 12 ? n * 60 : n;
  }
  return NaN;
}

/** Lit une heure « 10h30 », « 10:30 », « 10h » ; null si invalide. */
export function parseTime(input: string): number | null {
  const m = input.trim().toLowerCase().match(/^(\d{1,2})[h:]?(\d{2})?$/);
  if (!m) return null;
  const h = Number(m[1]);
  const mm = m[2] ? Number(m[2]) : 0;
  if (h > 24 || mm > 59) return null;
  return h * 60 + mm;
}

export function timeOptions(from: number, to: number, step: number): number[] {
  const out: number[] = [];
  for (let t = from; t <= to; t += step) out.push(t);
  return out;
}

/** Texte lisible sur une couleur de fond. */
export function textColorFor(hex: string): string {
  const n = parseInt(hex.slice(1), 16);
  const r = (n >> 16) & 255;
  const g = (n >> 8) & 255;
  const b = n & 255;
  return 0.299 * r + 0.587 * g + 0.114 * b > 150 ? "#1d2330" : "#ffffff";
}

export function weekPatternLabel(w: string): string {
  return w === "both" ? "Toutes les semaines" : w === "even" ? "Semaine paire" : "Semaine impaire";
}

export function weekShort(w: string): string {
  return w === "both" ? "" : w === "even" ? "S. paire" : "S. impaire";
}

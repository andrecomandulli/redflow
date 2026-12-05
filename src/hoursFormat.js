// How hours and money are written on the Hours page. Dollars arrive as whole cents.

const dollars = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });
const decimals = { minimumFractionDigits: 2, maximumFractionDigits: 2 };

export const usd = (cents) => (cents == null ? "—" : dollars.format(cents / 100));

/** "+$10.00", "−$4.50" or "$0.00". */
export function signedUsd(cents) {
  if (cents == null) return "—";
  if (cents === 0) return dollars.format(0);
  return `${cents > 0 ? "+" : "−"}${dollars.format(Math.abs(cents) / 100)}`;
}

export const local = (amount) => (amount == null ? "—" : amount.toLocaleString("en-US", decimals));

export const hours = (value) => value.toLocaleString("en-US", decimals);

/** 150 minutes as "2:30". */
export const hm = (minutes) => `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}`;

/** "2:30" as 150 minutes, or null. Only for previews: the app checks it again when saving. */
export function minutesOf(text) {
  const match = /^\s*(\d*)(?::(\d\d))?\s*$/.exec(text);
  if (!match || (!match[1] && !match[2])) return null;
  const total = Number(match[1] || 0) * 60 + Number(match[2] || 0);
  return Number(match[2] || 0) < 60 && total > 0 && total <= 1440 ? total : null;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** "4 Dec", or "4 Dec 2027" when `withYear`, like the cycle names. */
export function shortDay(day, withYear = false) {
  const [year, month, date] = day.split("-").map(Number);
  return `${date} ${MONTHS[month - 1]}${withYear ? ` ${year}` : ""}`;
}

export const weekdayOf = (day) => (day ? new Date(`${day}T12:00`).toLocaleDateString("en-US", { weekday: "short" }) : "");

/** A class for a difference: gain above zero, loss below. */
export const diffClass = (cents) => (cents == null || cents === 0 ? "" : cents > 0 ? "gain" : "loss");

/** What local amounts are called. */
export const localName = (report) => report.local_name || "local";

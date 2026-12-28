const fullDate = new Intl.DateTimeFormat('ru', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });
const shortDate = new Intl.DateTimeFormat('ru', { day: 'numeric', month: 'long', timeZone: 'UTC' });
const weekday = new Intl.DateTimeFormat('ru', { weekday: 'long', timeZone: 'UTC' });
const month = new Intl.DateTimeFormat('ru', { month: 'long', timeZone: 'UTC' });
const number = new Intl.NumberFormat('ru');
const plural = new Intl.PluralRules('ru');
export const capitalize = (value: string) => value.charAt(0).toUpperCase() + value.slice(1);
const parse = (value: string) => new Date(value.slice(0, 10) + 'T12:00:00Z');
export const dateLabel = (value: string | null, full = false) => value && Number.isFinite(+parse(value)) ? (full ? fullDate : shortDate).format(parse(value)).replace(/ г\.$/, '') : 'Без даты';
export const weekdayLabel = (value: string | null) => value && Number.isFinite(+parse(value)) ? capitalize(weekday.format(parse(value))) : '';
export const monthLabel = (value: string | null) => value && Number.isFinite(+parse(value)) ? capitalize(month.format(parse(value))) + ' ' + value.slice(0, 4) : 'Без даты';
export const duration = (seconds: number) => Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');
export function quantity(n: number, forms: [string,string,string]) {
  const form = plural.select(n);
  return number.format(n) + ' ' + forms[form === 'one' ? 0 : form === 'few' ? 1 : 2];
}
export function size(bytes: string) {
  const n = Number(bytes);
  if (n >= 1e9) return (n / 1e9).toLocaleString('ru', { maximumFractionDigits: 1 }) + ' ГБ';
  if (n >= 1e6) return (n / 1e6).toLocaleString('ru', { maximumFractionDigits: n >= 100e6 ? 0 : 1 }) + ' МБ';
  if (n >= 1e3) return Math.round(n / 1e3) + ' КБ';
  return n + ' Б';
}
export const abbreviate = (path: string) => path.length < 31 ? path : path.slice(0, 13) + '…' + path.slice(-15);

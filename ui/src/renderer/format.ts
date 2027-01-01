// Numbers, sizes and dates, in the format of the language shown.

const { language, locale } = window.rollback;
const french = language === 'fr';

const formatters = new Map<string, Intl.DateTimeFormat>();

export function date(time: number, options: Intl.DateTimeFormatOptions): string {
  const key = JSON.stringify(options);
  let formatter = formatters.get(key);
  if (!formatter) formatters.set(key, (formatter = new Intl.DateTimeFormat(locale, options)));
  return formatter.format(time);
}

/** "23:42", or "11:42 PM". */
export const clock = (time: number) => date(time, { hour: french ? '2-digit' : 'numeric', minute: '2-digit' });

const numbers = [0, 1].map(
  (digits) => new Intl.NumberFormat(locale, { minimumFractionDigits: digits, maximumFractionDigits: digits }),
);
const loose = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });

export const decimal = (value: number) => numbers[1]!.format(value);
/** 82.5, or 120. */
export const rate = (value: number) => loose.format(value);

const percents = new Intl.NumberFormat(locale, { style: 'percent' });
/** "50%", from 50. */
export const percent = (value: number) => percents.format(value / 100);

const MB = 1024 ** 2;
const GB = 1024 ** 3;
const [mb, gb, tb] = french ? ['Mo', 'Go', 'To'] : ['MB', 'GB', 'TB'];

/** As Windows Explorer counts: 1 GB is 1024 MB. */
export function size(bytes: number): string {
  if (bytes >= 1000 * GB) return `${loose.format(bytes / GB / 1024)} ${tb}`;
  if (bytes >= 10 * GB) return `${numbers[0]!.format(bytes / GB)} ${gb}`;
  if (bytes >= 1000 * MB) return `${decimal(bytes / GB)} ${gb}`;
  return `${numbers[0]!.format(bytes / MB)} ${mb}`;
}

/** Limits and disks, always in whole GB. */
export function gigabytes(bytes: number): string {
  if (bytes >= 1000 * GB) return `${loose.format(bytes / GB / 1024)} ${tb}`;
  return `${numbers[0]!.format(bytes / GB)} ${gb}`;
}

/** "5 min", or "45 s". */
export function duration(seconds: number): string {
  const whole = Math.round(seconds);
  // A buffer always holds a little more or a little less than asked.
  if (whole >= 58) return `${Math.max(1, Math.round(whole / 60))} min`;
  return `${whole} s`;
}

/** "2 min 20 s". */
export function exact(seconds: number): string {
  const whole = Math.round(seconds);
  const [minutes, rest] = [Math.floor(whole / 60), whole % 60];
  return [minutes && `${minutes} min`, (rest || !minutes) && `${rest} s`].filter(Boolean).join(' ');
}

/** A recording is as long as the buffer, more or less. A kept moment is to the second. */
export const lengthOf = (clip: { adjusted: boolean; duration: number }) =>
  clip.adjusted ? exact(clip.duration) : duration(clip.duration);

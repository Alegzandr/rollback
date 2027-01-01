export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The same place, moved inside the screen that shows most of it. Nothing when that screen is gone,
 * or when these are not numbers. */
export function fit(place: Area, screens: Area[], smallest: { width: number; height: number }): Area | null {
  const { x, y, width, height } = place;
  if (![x, y, width, height].every(Number.isFinite)) return null;
  const common = (from: number, size: number, other: number, otherSize: number) =>
    Math.max(0, Math.min(from + size, other + otherSize) - Math.max(from, other));
  const seen = (area: Area) => common(x, width, area.x, area.width) * common(y, height, area.y, area.height);
  const screen = screens.toSorted((a, b) => seen(b) - seen(a))[0];
  if (!screen || seen(screen) === 0) return null;
  const size = {
    width: Math.round(Math.max(smallest.width, Math.min(width, screen.width))),
    height: Math.round(Math.max(smallest.height, Math.min(height, screen.height))),
  };
  return {
    ...size,
    x: Math.round(Math.max(screen.x, Math.min(x, screen.x + screen.width - size.width))),
    y: Math.round(Math.max(screen.y, Math.min(y, screen.y + screen.height - size.height))),
  };
}

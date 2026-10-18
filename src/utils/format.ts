export const shortHash = (hash: string): string => hash.slice(0, 7);

export function relativeTime(seconds: number, now = Date.now()): string {
  const elapsed = Math.max(0, now / 1000 - seconds);
  if (elapsed < 60) return 'now';
  if (elapsed < 3600) return `${Math.floor(elapsed / 60)}m ago`;
  if (elapsed < 86400) return `${Math.floor(elapsed / 3600)}h ago`;
  if (elapsed < 86400 * 7) return `${Math.floor(elapsed / 86400)}d ago`;
  return new Date(seconds * 1000).toLocaleDateString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });
}

export const fullDate = (seconds: number): string => new Date(seconds * 1000).toLocaleString();

export const LANE_COLORS = [
  'var(--graph-color-0, #4c9df3)',
  'var(--graph-color-1, #b57edc)',
  'var(--graph-color-2, #3fb68b)',
  'var(--graph-color-3, #e5a13a)',
  'var(--graph-color-4, #e06c75)',
  'var(--graph-color-5, #56b6c2)',
  'var(--graph-color-6, #c678dd)',
  'var(--graph-color-7, #98c379)',
  'var(--graph-color-8, #f07178)',
  'var(--graph-color-9, #82aaff)',
  'var(--graph-color-10, #c792ea)',
  'var(--graph-color-11, #ffcb6b)',
  'var(--graph-color-12, #89ddff)',
  'var(--graph-color-13, #f78c6c)',
  'var(--graph-color-14, #80cbc4)',
  'var(--graph-color-15, #ff5370)',
];

export const getLaneColor = (colorIndex: number): string =>
  LANE_COLORS[Math.abs(colorIndex) % LANE_COLORS.length];

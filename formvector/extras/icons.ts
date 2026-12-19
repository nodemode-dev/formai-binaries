const S = (body: string, w = 1.5): string => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
const SQO = (x: number, y: number, s = 3): string => `<rect x="${x - s / 2}" y="${y - s / 2}" width="${s}" height="${s}"/>`;

export const EXTRA_ICONS: Record<string, string> = {
  xVectorBrush: S('<path d="M20.5 3.5 14 10"/><path d="M14 10c-1.7-.5-3.4.3-3.8 2.1-.3 1.3-1 2-2.2 2.4 2.4 1.1 5.4.5 6.3-1.7.4-1 .3-2-.3-2.8z"/><path d="M3 20.5c2.6.3 4.6-.3 6.6-1.5" stroke-width="2.4"/>'),
  xToPath: S(`<path d="M4 17c2-6 8-10 16-9" stroke-width="3" stroke-opacity=".35"/><path d="M4 17c2-6 8-10 16-9"/>${SQO(4, 17)}${SQO(20, 8)}${SQO(10.5, 10.5)}`),
  xMagnet: S('<path d="M5 4v8.5a7 7 0 0 0 14 0V4h-4.5v8.5a2.5 2.5 0 0 1-5 0V4z"/><path d="M5 7.5h4.5M14.5 7.5H19"/>'),
  xPalette: S('<rect x="3" y="3.5" width="6.5" height="6.5" rx="1.2"/><rect x="3" y="14" width="6.5" height="6.5" rx="1.2"/><path d="M9.5 6.75h2.75a2.5 2.5 0 0 1 2.5 2.5v5.5a2.5 2.5 0 0 1-2.5 2.5H9.5"/><circle cx="18.25" cy="12" r="2.75"/><path d="M14.75 12h.75"/>'),
  xStyle: S('<path d="M3.5 18c3-7 10-11 17-11" stroke-dasharray="0 4.2" stroke-width="2.6"/><path d="M3.5 18c3-7 10-11 17-11" stroke-opacity=".35"/>'),
};

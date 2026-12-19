const S = (body: string, w = 1.5): string => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;
const SQO = (x: number, y: number, s = 3): string => `<rect x="${x - s / 2}" y="${y - s / 2}" width="${s}" height="${s}"/>`;

export const EXTRA_ICONS: Record<string, string> = {
  xVectorBrush: S('<path d="M20.5 3.5 14 10"/><path d="M14 10c-1.7-.5-3.4.3-3.8 2.1-.3 1.3-1 2-2.2 2.4 2.4 1.1 5.4.5 6.3-1.7.4-1 .3-2-.3-2.8z"/><path d="M3 20.5c2.6.3 4.6-.3 6.6-1.5" stroke-width="2.4"/>'),
  xToPath: S(`<path d="M4 17c2-6 8-10 16-9" stroke-width="3" stroke-opacity=".35"/><path d="M4 17c2-6 8-10 16-9"/>${SQO(4, 17)}${SQO(20, 8)}${SQO(10.5, 10.5)}`),
  xMagnet: S('<path d="M5 4v8.5a7 7 0 0 0 14 0V4h-4.5v8.5a2.5 2.5 0 0 1-5 0V4z"/><path d="M5 7.5h4.5M14.5 7.5H19"/>'),
  xPalette: S('<rect x="3" y="3.5" width="6.5" height="6.5" rx="1.2"/><rect x="3" y="14" width="6.5" height="6.5" rx="1.2"/><path d="M9.5 6.75h2.75a2.5 2.5 0 0 1 2.5 2.5v5.5a2.5 2.5 0 0 1-2.5 2.5H9.5"/><circle cx="18.25" cy="12" r="2.75"/><path d="M14.75 12h.75"/>'),
  xStyle: S('<path d="M3.5 18c3-7 10-11 17-11" stroke-dasharray="0 4.2" stroke-width="2.6"/><path d="M3.5 18c3-7 10-11 17-11" stroke-opacity=".35"/>'),
  xFill: S('<path d="M4 11.5 11 4.5l7.5 7.5-7 7a2 2 0 0 1-2.8 0L4 14.3a2 2 0 0 1 0-2.8z"/><path d="M4.5 12h13.5"/><path d="M20 15.5c1 1.6 1.4 2.6 1.4 3.2a1.4 1.4 0 0 1-2.8 0c0-.6.4-1.6 1.4-3.2z"/>'),
  xStrokeEraser: S('<path d="M3 19c3-3 5-4 7-4" stroke-width="2.6"/><path d="M15.5 4.5 20 9l-7.5 7.5H8.5v-4z"/><path d="M12 8l4.5 4.5"/><path d="M14 20h7"/>'),
  xGap: S('<path d="M4 18V8a4 4 0 0 1 4-4h8a4 4 0 0 1 4 4v10"/><path d="M4 18h16" stroke-dasharray="2.5 2.5"/>'),
  xSmoothLine: S('<path d="M3 15c2-4 3-4 4.5-1s2.5 3 4.5-1 3-4 4.5-1" stroke-opacity=".35"/><path d="M3 17c4-5 7-7 9-7s5 2 9 7"/>'),
  xThicker: S('<path d="M3 16c4-6 10-8 18-7" stroke-width="3.4"/><path d="M18 3.5v4M16 5.5h4"/>'),
  xThinner: S('<path d="M3 16c4-6 10-8 18-7" stroke-width="1"/><path d="M16 5.5h4"/>'),
  xWeld: S('<path d="M3 17c2-4 4-6 8-6"/><path d="M13 11c4 0 6-2 8-6"/><circle cx="12" cy="11" r="1.6"/>'),
  xSplit: S('<path d="M3 17c2-4 4-6 6.5-6.5"/><path d="M14.5 10.5c3-.6 5-2.5 6.5-5.5"/><path d="M12 6v10" stroke-dasharray="1.5 2"/>'),
  xMerge: S('<circle cx="9" cy="12" r="5.5"/><path d="M13.6 8.9A5.5 5.5 0 1 1 13.6 15.1"/>'),
  xToStroke: S(`<path d="M4 17c2-6 8-10 16-9"/>${SQO(4, 17)}${SQO(20, 8)}<path d="M4 17c2-6 8-10 16-9" stroke-width="3" stroke-opacity=".35" transform="translate(0 2.5)"/>`),
};

// The levels of the drawing tools' Snap setting and their reach in screen pixels; tools/snap-ends.ts finds the place.
export type SnapLevel = 'off' | 'low' | 'medium' | 'high';
export const SNAP_LEVELS: ReadonlyArray<readonly [SnapLevel, string]> = [['off', 'Off'], ['low', 'Low'], ['medium', 'Medium'], ['high', 'High']];
export const SNAP_REACH: Record<SnapLevel, number> = { off: 0, low: 6, medium: 12, high: 20 };

// Saving the map as a picture (PNG): the whole map at full size, whatever the camera shows, on the page's background.
// The boxes are HTML, so the picture is taken from the page itself (html-to-image), not drawn again.
import { toPng } from 'html-to-image';

export type Bounds = { x: number; y: number; width: number; height: number };
/** Room left around the map, so arrows that swing past the outermost boxes aren't cut. */
export const PICTURE_PAD = 48;
/** Browsers refuse a canvas much larger than this on a side; a bigger map is saved at a smaller scale. */
const MAX_SIDE = 12000;

/** The picture's size, where the map's corner goes, and how many pixels a map pixel gets (2 unless the map is huge). */
export function pictureFrame(bounds: Bounds, pad = PICTURE_PAD): { width: number; height: number; x: number; y: number; ratio: number } {
  const width = Math.ceil(bounds.width + 2 * pad);
  const height = Math.ceil(bounds.height + 2 * pad);
  return { width, height, x: pad - bounds.x, y: pad - bounds.y, ratio: Math.min(2, MAX_SIDE / Math.max(width, height)) };
}

/** A file name from the map's id in the page's address (`/m/<id>`). */
export const pictureName = (path: string): string => `${path.split('/').filter(Boolean).pop()?.replace(/[^\w.-]+/g, '-') || 'nonio-map'}.png`;

/** Take the picture of the map inside `flow` (the React Flow element) and download it. */
export async function savePicture(flow: HTMLElement, bounds: Bounds, name: string): Promise<void> {
  const viewport = flow.querySelector<HTMLElement>('.react-flow__viewport');
  if (!viewport) throw new Error('The map is not on the page yet.');
  const f = pictureFrame(bounds);
  const url = await toPng(viewport, {
    backgroundColor: getComputedStyle(flow).backgroundColor,
    width: f.width,
    height: f.height,
    pixelRatio: f.ratio,
    style: { width: `${f.width}px`, height: `${f.height}px`, transform: `translate(${f.x}px, ${f.y}px) scale(1)` },
  });
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
}

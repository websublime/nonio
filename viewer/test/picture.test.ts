// The frame of a saved picture: the whole map with room around it, at twice the size unless that is too big to draw.
import { describe, expect, it } from 'vitest';
import { PICTURE_PAD, pictureFrame, pictureName } from '../src/picture';

describe('pictureFrame', () => {
  it('fits the map with room around it and moves its corner to the padding', () => {
    const f = pictureFrame({ x: -30, y: 120, width: 1000, height: 600 });
    expect(f).toEqual({ width: 1000 + 2 * PICTURE_PAD, height: 600 + 2 * PICTURE_PAD, x: PICTURE_PAD + 30, y: PICTURE_PAD - 120, ratio: 2 });
  });

  it('draws a huge map at a smaller scale', () => {
    const f = pictureFrame({ x: 0, y: 0, width: 20000, height: 500 });
    expect(f.ratio).toBeLessThan(1);
    expect(f.width * f.ratio).toBeLessThanOrEqual(12000);
  });
});

describe('pictureName', () => {
  it('names the file after the map', () => {
    expect(pictureName('/m/patient-converts')).toBe('patient-converts.png');
    expect(pictureName('/')).toBe('nonio-map.png');
  });
});

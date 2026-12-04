import { describe, expect, it } from 'vitest';
import { exportFile } from '../src/c4';

describe('exportFile', () => {
  it('names the download after the map and the format', () => {
    expect(exportFile('shop-containers', 'structurizr')).toBe('shop-containers.dsl');
    expect(exportFile('shop-containers', 'mermaid-c4')).toBe('shop-containers.mmd');
  });
});

// C4 notation for a container map: names, technologies, people, and the export file names.
import { describe, expect, it } from 'vitest';
import { c4Caption, c4Element, exportFile, splitName, zoomOf } from '../src/c4';

describe('exportFile', () => {
  it('names the download after the map and the format', () => {
    expect(exportFile('shop-containers', 'structurizr')).toBe('shop-containers.dsl');
    expect(exportFile('shop-containers', 'mermaid-c4')).toBe('shop-containers.mmd');
  });
});

describe('C4 notation', () => {
  const at = (...files: string[]) => files.map((file) => ({ file }));

  it('splits the technology off the name', () => {
    expect(splitName('API (Spring Boot)')).toEqual(['API', 'Spring Boot']);
    expect(splitName('Web app')).toEqual(['Web app', null]);
    expect(splitName('Odd ()')).toEqual(['Odd ()', null]);
  });

  it('says what each box is', () => {
    expect(c4Caption(c4Element({ kind: 'step', name: 'API (Spring Boot)', evidence: at('api/build.gradle.kts') }))).toBe('Container: Spring Boot');
    expect(c4Caption(c4Element({ kind: 'store', name: 'Database (Postgres)', evidence: at('docker-compose.yml') }))).toBe('Database: Postgres');
    expect(c4Caption(c4Element({ kind: 'step', name: 'Worker', evidence: at('worker/package.json') }))).toBe('Container');
  });

  it('takes an outside box citing only screens for a person, and one citing code for an outside system', () => {
    expect(c4Element({ kind: 'external', name: 'Shopper', evidence: at('web/src/OrderList.vue') }).type).toBe('Person');
    expect(c4Element({ kind: 'external', name: 'Stripe', evidence: at('api/src/pay.ts') }).type).toBe('Software System');
    expect(c4Element({ kind: 'external', name: 'Mixed', evidence: at('web/App.tsx', 'api/pay.ts') }).type).toBe('Software System');
  });
});

describe('C4 notation on a context map', () => {
  it('takes every box that is not outside for a software system of the repo', () => {
    expect(c4Element({ kind: 'step', name: 'Shop', evidence: [{ file: 'docker-compose.yml' }] }, 'context').type).toBe('Software System');
    expect(c4Element({ kind: 'external', name: 'Shopper', evidence: [{ file: 'web/src/OrderList.vue' }] }, 'context').type).toBe('Person');
  });
});

describe('zooming in on a C4 map', () => {
  it('opens a system’s containers from a context map', () => {
    const z = zoomOf('context', { kind: 'step', name: 'Shop', evidence: [{ file: 'docker-compose.yml' }] });
    expect(z).toMatchObject({ label: 'Open its containers', level: 'containers' });
    expect(z?.question).toContain('Shop');
  });

  it('opens how an app works inside from a container map, kept to its folder', () => {
    const z = zoomOf('containers', { kind: 'step', name: 'API (Spring Boot)', evidence: [{ file: 'backend/build.gradle.kts' }] });
    expect(z?.level).toBeUndefined();
    expect(z?.question).toBe('How does API work inside: its main parts and how they call each other? Only the code under backend/.');
    expect(zoomOf('containers', { kind: 'step', name: 'Root', evidence: [{ file: 'package.json' }] })?.question).toContain('Only the code at the repo root.');
  });

  it('has nothing below people, outside systems, data stores or a map of another kind', () => {
    expect(zoomOf('containers', { kind: 'external', name: 'Stripe', evidence: [{ file: 'a.ts' }] })).toBeNull();
    expect(zoomOf('containers', { kind: 'store', name: 'DB', evidence: [{ file: 'docker-compose.yml' }] })).toBeNull();
    expect(zoomOf(undefined, { kind: 'step', name: 'x', evidence: [{ file: 'package.json' }] })).toBeNull();
  });
});

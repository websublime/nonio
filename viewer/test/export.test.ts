// C4 notation for a container map: names, technologies, people, and the export file names.
import { describe, expect, it } from 'vitest';
import { c4Caption, c4Element, exportFile, splitName } from '../src/c4';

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

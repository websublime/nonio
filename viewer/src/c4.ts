// C4 notation for a container or context map (D36): what each box is in C4 terms, its technology from the name, and the formats
// a container map exports to. The same rules as `nonio-core/src/export.rs`, so the page and the export agree.

export type ExportFormat = 'structurizr' | 'mermaid-c4';
export const exportFile = (id: string, format: ExportFormat) => `${id}.${format === 'structurizr' ? 'dsl' : 'mmd'}`;

export type C4Type = 'Person' | 'Software System' | 'Container' | 'Database';
export type C4Element = { type: C4Type; name: string; technology: string | null };

/** `API (Spring Boot)` → `API` and `Spring Boot`. */
export function splitName(name: string): [string, string | null] {
  const n = name.trim();
  const open = n.lastIndexOf(' (');
  if (open >= 0 && n.endsWith(')')) {
    const tech = n.slice(open + 2, -1).trim();
    if (tech) return [n.slice(0, open).trim(), tech];
  }
  return [n, null];
}

/** Files a person acts in: a page or a component of one. */
const UI_FILE = /\.(vue|svelte|astro|html?|[jt]sx)$/i;

/**
 * An outside box is a person when it cites a screen (the entry where they act), and an outside system when it cites
 * the code that calls it.
 */
export function isPerson(node: { kind: string; evidence: { file: string }[] }): boolean {
  return node.kind === 'external' && node.evidence.length > 0 && node.evidence.every((e) => UI_FILE.test(e.file));
}

/** A box in C4 terms. On a context map every box that isn't outside is one of the repo's software systems. */
export function c4Element(node: { kind: string; name: string; evidence: { file: string }[] }, level: 'containers' | 'context' = 'containers'): C4Element {
  const [name, technology] = splitName(node.name);
  const type: C4Type =
    node.kind === 'external' ? (isPerson(node) ? 'Person' : 'Software System') : level === 'context' ? 'Software System' : node.kind === 'store' ? 'Database' : 'Container';
  return { type, name, technology };
}

/** The type line under a box's name, as C4 writes it: `[Container: Spring Boot]`. */
export const c4Caption = (e: C4Element) => (e.technology && e.type !== 'Person' ? `${e.type}: ${e.technology}` : e.type);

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

/** Files that make a box a container: the manifests the checker reads as the code under their folder (D36). */
const MANIFESTS = ['package.json', 'pom.xml', 'build.gradle', 'build.gradle.kts', 'pyproject.toml', 'go.mod', 'Cargo.toml', 'Dockerfile'];

/** One level down from a box on a C4 map: the map to make (or open) for it. */
export type Zoom = { label: string; title: string; question: string; level?: 'containers' };

/**
 * Zooming in: a system on a context map opens its containers; an app on a container map opens how it works inside
 * (an ordinary map, kept to the code under its manifest's folder). Outside boxes, people and data stores have no
 * level below them here.
 */
export function zoomOf(view: string | undefined, node: { kind: string; name: string; evidence: { file: string }[] }): Zoom | null {
  if (node.kind === 'external') return null;
  const [name] = splitName(node.name);
  if (view === 'context') {
    return { label: 'Open its containers', title: `A container map of ${name}: the apps and data stores it runs, and how they talk`, question: `What containers make up ${name}, and how do they talk to each other?`, level: 'containers' };
  }
  if (view !== 'containers' || node.kind === 'store') return null;
  const file = node.evidence[0]?.file ?? '';
  const slash = file.lastIndexOf('/');
  const manifest = MANIFESTS.includes(file.slice(slash + 1));
  const folder = manifest ? (slash >= 0 ? file.slice(0, slash) : '') : null;
  const where = folder === null ? '' : folder ? ` Only the code under ${folder}/.` : ' Only the code at the repo root.';
  return { label: 'Open its components', title: `A map of how ${name} works inside: its main parts and how they call each other`, question: `How does ${name} work inside: its main parts and how they call each other?${where}` };
}

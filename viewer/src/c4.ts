// The C4 formats a container map exports to (D36), and the file each is saved as.
export type ExportFormat = 'structurizr' | 'mermaid-c4';
export const exportFile = (id: string, format: ExportFormat) => `${id}.${format === 'structurizr' ? 'dsl' : 'mmd'}`;

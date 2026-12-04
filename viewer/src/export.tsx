// Downloading a container map as a C4 model (D36): Structurizr DSL or Mermaid C4, only what the check confirmed.
import { useEffect, useState } from 'react';
import { exportMap } from './api';
import type { ExportFormat } from './c4';

const FORMATS: { format: ExportFormat; label: string; title: string }[] = [
  { format: 'structurizr', label: 'Structurizr', title: 'Structurizr DSL (.dsl)' },
  { format: 'mermaid-c4', label: 'Mermaid', title: 'Mermaid C4 diagram (.mmd)' },
];

function save(text: string, file: string) {
  const url = URL.createObjectURL(new Blob([text], { type: 'text/plain;charset=utf-8' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = file;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

export function ExportButton({ mapId, onError }: { mapId: string; onError: (message: string) => void }) {
  const [choosing, setChoosing] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!choosing) return;
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') setChoosing(false); };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [choosing]);

  const run = (format: ExportFormat) => {
    setBusy(true);
    exportMap(mapId, format)
      .then(({ text, file }) => save(text, file), (e: Error) => onError(e.message))
      .finally(() => { setBusy(false); setChoosing(false); });
  };

  if (choosing) {
    return (
      <span className="stop-ask" role="group" aria-label="Export as a C4 model">
        <span className="stop-ask-text">C4 model as</span>
        {FORMATS.map((f) => (
          <button key={f.format} className="pill-btn" disabled={busy} title={f.title} onClick={() => run(f.format)}>{f.label}</button>
        ))}
        <button className="pill-btn" onClick={() => setChoosing(false)}>Cancel</button>
      </span>
    );
  }
  return (
    <button className="pill-btn" title="Download the confirmed boxes and arrows as a C4 model" onClick={() => setChoosing(true)}>
      Export C4
    </button>
  );
}

export function save(db: { insert: (table: string, row: object) => unknown }) {
  return db.insert('stock', { count: 1 });
}

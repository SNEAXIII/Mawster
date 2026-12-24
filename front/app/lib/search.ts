/** Fold case, accents, spaces and punctuation: "antman" finds "Ant-Man", "aegon" finds "Ægon". */
export function normalizeSearch(value: string): string {
  return value
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/æ/gi, 'ae')
    .toLowerCase()
    .replace(/[^a-z0-9]/g, '')
}

/** True when `query` is empty once normalized, or found in one of `fields`. */
export function matchesSearch(query: string, ...fields: (string | null | undefined)[]): boolean {
  const q = normalizeSearch(query)
  return !q || fields.some((field) => !!field && normalizeSearch(field).includes(q))
}

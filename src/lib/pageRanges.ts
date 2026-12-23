// Page lists as people type them: "1-3, 5, 8-". No imports, so that `node --test` can run the tests.

export type PageRange = [start: number, end: number];

export type Parsed<T> = { ok: true; value: T } | { ok: false; error: string };

const fail = (error: string) => ({ ok: false as const, error });

/** Ranges in the order they were typed. "5-3" stays reversed, "8-" ends at the last page. */
export function parseRanges(text: string, pageCount: number): Parsed<PageRange[]> {
  const parts = text
    .normalize('NFKC')
    .replace(/[–—−~至到]/g, '-')
    .replace(/\s*-\s*/g, '-')
    .split(/[,、;\s]+/)
    .filter(Boolean);

  const ranges: PageRange[] = [];
  for (const part of parts) {
    const match = /^(\d*)(-?)(\d*)$/.exec(part);
    if (!match || part === '-') return fail(`无法识别“${part}”，请输入页码，例如 1-3, 5`);

    const [, first, dash, last] = match;
    const start = first ? Number(first) : 1;
    const end = dash ? (last ? Number(last) : pageCount) : start;
    for (const page of [start, end]) {
      if (page < 1 || page > pageCount) return fail(`第 ${page} 页不存在（共 ${pageCount} 页）`);
    }
    ranges.push([start, end]);
  }
  return { ok: true, value: ranges };
}

/** All pages of the ranges, one by one. */
export function expandRanges(ranges: PageRange[]): number[] {
  return ranges.flatMap(([start, end]) => {
    const step = start <= end ? 1 : -1;
    return Array.from({ length: Math.abs(end - start) + 1 }, (_, index) => start + index * step);
  });
}

/** The shortest text for a list of pages, keeping its order: [1, 2, 3, 5] → "1-3, 5". */
export function formatPages(pages: Iterable<number>): string {
  const ranges: PageRange[] = [];
  for (const page of pages) {
    const current = ranges[ranges.length - 1];
    if (current && page === current[1] + 1) current[1] = page;
    else ranges.push([page, page]);
  }
  return formatRanges(ranges);
}

export function formatRanges(ranges: PageRange[]): string {
  return ranges.map(([start, end]) => (start === end ? `${start}` : `${start}-${end}`)).join(', ');
}

export function allPages(pageCount: number): number[] {
  return Array.from({ length: pageCount }, (_, index) => index + 1);
}

/** The pages from 1 to `pageCount` that are not in `pages`. */
export function missingPages(pages: Iterable<number>, pageCount: number): number[] {
  const present = new Set(pages);
  return allPages(pageCount).filter((page) => !present.has(page));
}

/** Pages to act on, sorted and without duplicates. */
export function parseSelection(text: string, pageCount: number): Parsed<number[]> {
  const ranges = parseRanges(text, pageCount);
  if (!ranges.ok) return ranges;
  return { ok: true, value: [...new Set(expandRanges(ranges.value))].sort((a, b) => a - b) };
}

/** A new order, which must name every page exactly once. */
export function parseOrder(text: string, pageCount: number): Parsed<number[]> {
  const ranges = parseRanges(text, pageCount);
  if (!ranges.ok) return ranges;

  const order = expandRanges(ranges.value);
  const duplicate = order.find((page, index) => order.indexOf(page) !== index);
  if (duplicate !== undefined) return fail(`第 ${duplicate} 页重复出现`);
  const missing = missingPages(order, pageCount);
  if (missing.length > 0) return fail(`还缺第 ${formatPages(missing)} 页`);
  return { ok: true, value: order };
}

/** The files of a split: one per range. A page may only go into one file. */
export function parseSplit(text: string, pageCount: number): Parsed<PageRange[]> {
  const ranges = parseRanges(text, pageCount);
  if (!ranges.ok) return ranges;

  const seen = new Set<number>();
  for (const [start, end] of ranges.value) {
    if (start > end) return fail(`“${start}-${end}”的起始页大于结束页`);
    for (let page = start; page <= end; page++) {
      if (seen.has(page)) return fail(`第 ${page} 页重复出现`);
      seen.add(page);
    }
  }
  return ranges;
}

/** Start a new file at `page`, or join it to the file before if one already starts there. */
export function toggleCut(files: PageRange[], page: number): PageRange[] {
  const index = files.findIndex(([start, end]) => start <= page && page <= end);
  if (index < 0) {
    const position = files.findIndex(([start]) => start > page);
    const at = position < 0 ? files.length : position;
    return [...files.slice(0, at), [page, page], ...files.slice(at)];
  }

  const [start, end] = files[index];
  if (page > start) {
    return [...files.slice(0, index), [start, page - 1], [page, end], ...files.slice(index + 1)];
  }
  const previous = files[index - 1];
  if (previous && previous[1] === page - 1) {
    return [...files.slice(0, index - 1), [previous[0], end], ...files.slice(index + 1)];
  }
  return files;
}

/** Move the item at `from` so that it ends up before the item that is now at `gap`. */
export function moveItem<T>(items: T[], from: number, gap: number): T[] {
  const result = [...items];
  const [moved] = result.splice(from, 1);
  result.splice(gap > from ? gap - 1 : gap, 0, moved);
  return result;
}

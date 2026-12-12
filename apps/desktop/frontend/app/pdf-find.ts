import type { PDFPageProxy, TextItem } from "pdfjs-dist/types/src/display/api";

export type MatchRect = { x: number; y: number; width: number; height: number };
export type PdfMatch = { page: number; rectangles: MatchRect[] };

const maxPageText = 150_000;
export const maxMatches = 2_000;

export async function findPageMatches(page: PDFPageProxy, query: string, limit: number): Promise<PdfMatch[]> {
  const content = await page.getTextContent();
  const viewport = page.getViewport({ scale: 1 });
  const runs: { start: number; end: number; item: TextItem }[] = [];
  let text = "";
  for (const item of content.items) {
    if (!("str" in item) || !item.str) continue;
    if (text.length + item.str.length > maxPageText) break;
    const start = text.length;
    text += item.str.toLocaleLowerCase().replace(/\s/gu, " ");
    runs.push({ item, start, end: text.length });
    if (item.hasEOL && !text.endsWith(" ")) text += " ";
  }
  const found: PdfMatch[] = [];
  let index = 0;
  for (let from = text.indexOf(query); from >= 0 && found.length < limit; from = text.indexOf(query, from + query.length)) {
    const rectangles: MatchRect[] = [];
    const end = from + query.length;
    while (index < runs.length && runs[index].end <= from) index++;
    for (let cursor = index; cursor < runs.length && runs[cursor].start < end; cursor++) {
      const run = runs[cursor];
      const item = run.item;
      const count = run.end - run.start;
      let left = Math.max(0, from - run.start) / count;
      let right = Math.min(count, end - run.start) / count;
      if (item.dir === "rtl") [left, right] = [1 - right, 1 - left];
      const [a, b, c, d, x, y] = item.transform;
      const scale = Math.hypot(a, b);
      if (!(scale > 0 && item.width > 0)) continue;
      const advanceX = item.width * a / scale;
      const advanceY = item.width * b / scale;
      const corners = [[left, -0.2], [left, 0.85], [right, -0.2], [right, 0.85]].map(([fraction, offset]) =>
        viewport.convertToViewportPoint(x + advanceX * fraction + c * offset, y + advanceY * fraction + d * offset));
      const xs = corners.map(([x]) => x / viewport.width);
      const ys = corners.map(([, y]) => y / viewport.height);
      const minX = Math.min(...xs);
      const minY = Math.min(...ys);
      rectangles.push({ x: minX, y: minY, width: Math.max(...xs) - minX, height: Math.max(...ys) - minY });
    }
    found.push({ page: page.pageNumber, rectangles });
  }
  return found;
}

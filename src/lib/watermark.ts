const FONT = "'Outfit Variable', system-ui, -apple-system, 'Segoe UI', sans-serif";
const FONT_SIZE = 240;
const MAX_WIDTH = 3600;

/**
 * Text as a PNG, transparent around the letters. It uses the fonts of this computer, so it works
 * for every script and looks the same in every PDF reader.
 */
export async function drawWatermark(text: string): Promise<number[]> {
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d')!;
  const setFont = (size: number) => {
    context.font = `600 ${size}px ${FONT}`;
    context.textBaseline = 'alphabetic';
  };

  await document.fonts.load(`600 ${FONT_SIZE}px ${FONT}`, text);
  setFont(FONT_SIZE);
  const size = FONT_SIZE * Math.min(1, MAX_WIDTH / context.measureText(text).width);
  setFont(size);
  const metrics = context.measureText(text);
  // Letters may reach a little beyond their measured box.
  const edge = Math.ceil(size * 0.05);
  const left = Math.ceil(metrics.actualBoundingBoxLeft) + edge;
  const above = Math.ceil(metrics.actualBoundingBoxAscent) + edge;
  canvas.width = Math.max(1, left + Math.ceil(metrics.actualBoundingBoxRight) + edge);
  canvas.height = Math.max(1, above + Math.ceil(metrics.actualBoundingBoxDescent) + edge);
  setFont(size);
  context.fillText(text, left, above);

  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
  if (!blob) throw '无法生成水印';
  const bytes = await new Response(blob).arrayBuffer();
  return Array.from(new Uint8Array(bytes));
}

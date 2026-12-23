import { Channel, invoke } from '@tauri-apps/api/core';
import { save, open } from '@tauri-apps/plugin-dialog';

export interface PdfInfo {
  page_count: number;
  file_size: number;
  title: string | null;
  author: string | null;
  pdf_version: string;
  is_encrypted: boolean;
  /** Which password is needed first. With 'open', the file could not be read at all. */
  locked: 'open' | 'permissions' | null;
  /** Pages that are too damaged to read. */
  unreadable_pages: number;
  /** Why the file can only be shown, not edited. */
  not_editable: string | null;
}

/** An opened PDF, with the password it needs. */
export interface PdfSource {
  path: string;
  password: string | null;
}

/** What to draw over the pages. */
export type Marks =
  | {
      kind: 'numbers';
      vertical: 'top' | 'bottom';
      horizontal: 'left' | 'center' | 'right';
      firstPage: number;
      firstNumber: number;
      showTotal: boolean;
    }
  | {
      kind: 'watermark';
      /** PNG of the text */
      picture: number[];
      opacity: number;
      diagonal: boolean;
    };

const PREVIEW_SIDE = 1000;

interface ProcessOutput {
  message: string;
  output_path: string | null;
}

export interface ProcessResult extends ProcessOutput {
  success: boolean;
}

/** File size as a short text like "1.2 MB". */
export const formatFileSize = (bytes: number): string => {
  if (bytes === 0) return '0 B';
  const k = 1024;
  const sizes = ['B', 'KB', 'MB', 'GB'];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
};

export function useTauri() {
  const invokeProcess = async (
    command: string,
    args: Record<string, unknown>
  ): Promise<ProcessResult> => {
    const output = await invoke<ProcessOutput>(command, args);
    return { success: true, ...output };
  };

  const processFile = (
    command: string,
    { path, password }: PdfSource,
    args: Record<string, unknown>
  ) => invokeProcess(command, { filePath: path, password, ...args });

  const getPdfInfo = (filePath: string, password: string | null): Promise<PdfInfo> =>
    invoke('get_pdf_info', { filePath, password });

  const mergePdfs = (files: PdfSource[], outputPath: string) =>
    invokeProcess('merge_pdfs', {
      filePaths: files.map((file) => file.path),
      passwords: Object.fromEntries(
        files.filter((file) => file.password).map((file) => [file.path, file.password])
      ),
      outputPath,
    });

  const splitPdf = (file: PdfSource, ranges: [number, number][], outputDir: string) =>
    processFile('split_pdf', file, { ranges, outputDir });

  const deletePages = (file: PdfSource, pagesToDelete: number[], outputPath: string) =>
    processFile('delete_pages', file, { pagesToDelete, outputPath });

  const extractPages = (file: PdfSource, pagesToExtract: number[], outputPath: string) =>
    processFile('extract_pages', file, { pagesToExtract, outputPath });

  /** `rotations` holds page numbers and clockwise degrees. */
  const rotatePages = (file: PdfSource, rotations: [number, number][], outputPath: string) =>
    processFile('rotate_pages', file, { rotations, outputPath });

  const reorderPages = (file: PdfSource, newOrder: number[], outputPath: string) =>
    processFile('reorder_pages', file, { newOrder, outputPath });

  const compressPdf = (file: PdfSource, outputPath: string, quality: number) =>
    processFile('compress_pdf', file, { outputPath, quality });

  const protectPdf = (file: PdfSource, newPassword: string, outputPath: string) =>
    processFile('protect_pdf', file, { newPassword, outputPath });

  const unlockPdf = (file: PdfSource, outputPath: string) =>
    processFile('unlock_pdf', file, { outputPath });

  const markPdf = (file: PdfSource, marks: Marks, outputPath: string) =>
    processFile('mark_pdf', file, { marks, outputPath });

  /** A JPEG of one page, with the marks if there are any. */
  const previewMarks = ({ path, password }: PdfSource, page: number, marks: Marks | null) =>
    invoke<ArrayBuffer>(marks ? 'preview_marks' : 'page_thumbnail', {
      filePath: path,
      password,
      page,
      maxSide: PREVIEW_SIDE,
      ...(marks && { marks }),
    });

  /** `onPage` receives the number of finished pages. */
  const pdfToImages = (
    file: PdfSource,
    outputDir: string,
    format: string,
    dpi: number,
    onPage: (done: number) => void
  ) => {
    const channel = new Channel<number>();
    channel.onmessage = onPage;
    return processFile('pdf_to_images', file, { outputDir, format, dpi, onPage: channel });
  };

  const openFolder = async (path: string): Promise<void> => {
    await invoke('open_folder', { path });
  };

  const imagesToPdf = async (
    imagePaths: string[],
    outputPath: string
  ): Promise<ProcessResult> => {
    return await invokeProcess('images_to_pdf', { imagePaths, outputPath });
  };

  const selectPdfFiles = async (multiple = true): Promise<string[] | null> => {
    const result = await open({
      multiple,
      filters: [{ name: 'PDF', extensions: ['pdf'] }],
    });
    if (result === null) return null;
    return Array.isArray(result) ? result : [result];
  };

  const selectImageFiles = async (): Promise<string[] | null> => {
    const result = await open({
      multiple: true,
      filters: [{ name: 'Images', extensions: ['jpg', 'jpeg', 'png', 'gif', 'webp'] }],
    });
    if (result === null) return null;
    return Array.isArray(result) ? result : [result];
  };

  const selectOutputFile = async (defaultName: string): Promise<string | null> => {
    return await save({
      defaultPath: defaultName,
      filters: [{ name: 'PDF', extensions: ['pdf'] }],
    });
  };

  const selectOutputDir = async (): Promise<string | null> => {
    const result = await open({
      directory: true,
    });
    return result as string | null;
  };

  // Copy text to clipboard
  const copyToClipboard = async (text: string): Promise<boolean> => {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      return false;
    }
  };

  return {
    getPdfInfo,
    mergePdfs,
    splitPdf,
    deletePages,
    extractPages,
    compressPdf,
    protectPdf,
    unlockPdf,
    markPdf,
    previewMarks,
    pdfToImages,
    imagesToPdf,
    rotatePages,
    reorderPages,
    openFolder,
    selectPdfFiles,
    selectImageFiles,
    selectOutputFile,
    selectOutputDir,
    copyToClipboard,
  };
}

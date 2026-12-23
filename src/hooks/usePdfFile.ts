import { useCallback, useRef, useState } from 'react';
import { useAskPassword } from '../components/PasswordPrompt';
import { Thumbnails } from '../lib/thumbnails';
import { PdfInfo, PdfSource, useTauri } from './useTauri';

export interface PdfFile extends PdfSource {
  name: string;
  info: PdfInfo;
  thumbnails: Thumbnails;
}

export const baseName = (path: string) => path.split(/[/\\]/).pop() || path;

/** Read a PDF, asking for its password until it opens. Null if the user gives up. */
export function useOpenPdf(purpose: 'edit' | 'read') {
  const { getPdfInfo } = useTauri();
  const askPassword = useAskPassword();

  return async (path: string): Promise<{ info: PdfInfo; password: string | null } | null> => {
    let password: string | null = null;
    for (;;) {
      const info: PdfInfo = await getPdfInfo(path, password);
      if (!info.locked || (info.locked === 'permissions' && purpose === 'read')) {
        if (info.not_editable && purpose === 'edit') throw info.not_editable;
        return { info, password };
      }
      password = await askPassword({
        fileName: baseName(path),
        kind: info.locked,
        wrong: password !== null,
      });
      if (password === null) return null;
    }
  };
}

/** The one PDF a tool works on. */
export function usePdfFile(purpose: 'edit' | 'read' = 'edit') {
  const [file, setFile] = useState<PdfFile | null>(null);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const current = useRef<PdfFile | null>(null);
  const { selectPdfFiles } = useTauri();
  const openPdf = useOpenPdf(purpose);

  const replace = useCallback((next: PdfFile | null) => {
    current.current?.thumbnails.close();
    current.current = next;
    setFile(next);
    setError(null);
  }, []);

  const choose = async (onOpened?: (file: PdfFile) => void) => {
    setOpening(true);
    try {
      const paths = await selectPdfFiles(false);
      if (!paths?.length) return;
      const path = paths[0];
      const opened = await openPdf(path);
      if (!opened) return;
      const next = {
        ...opened,
        path,
        name: baseName(path),
        thumbnails: new Thumbnails(path, opened.password),
      };
      replace(next);
      onOpened?.(next);
    } catch (error) {
      setError(String(error));
    } finally {
      setOpening(false);
    }
  };

  const clear = useCallback(() => replace(null), [replace]);

  return { file, opening, error, choose, clear };
}

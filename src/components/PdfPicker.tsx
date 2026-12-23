import { FileText } from 'lucide-react';
import type { usePdfFile } from '../hooks/usePdfFile';
import { formatFileSize } from '../hooks/useTauri';
import { damagedPagesNote } from '../lib/damagedPages';
import Button from './Button';

interface PdfPickerProps {
  source: ReturnType<typeof usePdfFile>;
  onChoose: () => void;
  prompt: string;
  /** Classes for the file icon, like in PageHeader. */
  iconColor: string;
  /** What to say about a file that was opened with a password. */
  unlockedNote?: string;
}

/** Choose the PDF to work on, then show which one it is. */
export default function PdfPicker({
  source: { file, opening, error },
  onChoose,
  prompt,
  iconColor,
  unlockedNote = '已解锁，保存的文件不带密码',
}: PdfPickerProps) {
  const errorText = error && (
    <p role="alert" className="text-sm text-red-400 mt-4 whitespace-pre-line break-words">
      {error}
    </p>
  );

  if (!file) {
    return (
      <div className="bg-[#1a1a21] rounded-2xl border border-[#2e2e38] p-12 text-center mb-6">
        <div className="w-16 h-16 rounded-2xl bg-[#22222b] flex items-center justify-center mx-auto mb-4">
          <FileText className="text-zinc-500" size={28} />
        </div>
        <p className="text-zinc-400 mb-4">{prompt}</p>
        <Button onClick={onChoose} loading={opening}>
          选择 PDF 文件
        </Button>
        {errorText}
      </div>
    );
  }

  return (
    <div className="bg-[#1a1a21] rounded-2xl border border-[#2e2e38] p-4 mb-6">
      <div className="flex items-center gap-4">
        <div className={`w-12 h-12 rounded-xl flex items-center justify-center ${iconColor}`}>
          <FileText size={24} />
        </div>
        <div className="flex-1 min-w-0">
          <p className="text-white font-medium truncate">{file.name}</p>
          <p className="text-sm text-zinc-500">
            {file.info.page_count} 页 · {formatFileSize(file.info.file_size)} · PDF{' '}
            {file.info.pdf_version}
            {file.info.is_encrypted && <span className="ml-2 text-amber-400">{unlockedNote}</span>}
            {file.info.unreadable_pages > 0 && (
              <span className="ml-2 text-amber-400">
                {damagedPagesNote(file.info.unreadable_pages)}
              </span>
            )}
          </p>
        </div>
        <Button variant="ghost" size="sm" onClick={onChoose} loading={opening}>
          更换文件
        </Button>
      </div>
      {errorText}
    </div>
  );
}

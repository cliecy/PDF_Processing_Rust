import { useMemo, useState } from 'react';
import { Scissors } from 'lucide-react';
import Button from '../components/Button';
import PageGrid from '../components/PageGrid';
import PageTextInput from '../components/PageTextInput';
import PdfPicker from '../components/PdfPicker';
import ToolBar from '../components/ToolBar';
import ToolPage from '../components/ToolPage';
import { usePdfFile } from '../hooks/usePdfFile';
import { useProcess } from '../hooks/useProcess';
import { useTauri } from '../hooks/useTauri';
import {
  allPages,
  expandRanges,
  formatPages,
  formatRanges,
  missingPages,
  type PageRange,
  parseSplit,
  toggleCut,
} from '../lib/pageRanges';

export default function SplitPdf() {
  const source = usePdfFile();
  const { file } = source;
  // One range of pages for each new file.
  const [files, setFiles] = useState<PageRange[]>([]);
  const [invalidText, setInvalidText] = useState(false);
  const { loading, result, start, clearResult } = useProcess();
  const { splitPdf, selectOutputDir } = useTauri();
  const pageCount = file?.info.page_count ?? 0;

  const fileStartingAt = useMemo(
    () => new Map(files.map(([first], index) => [first, index + 1])),
    [files]
  );
  const unused = useMemo(() => missingPages(expandRanges(files), pageCount), [files, pageCount]);
  const unusedSet = useMemo(() => new Set(unused), [unused]);

  const handleSplit = () =>
    start(async () => {
      const outputDir = file && (await selectOutputDir());
      return outputDir ? splitPdf(file, files, outputDir) : null;
    });

  return (
    <ToolPage
      title="PDF 分割"
      description="将 PDF 分割为多个文件"
      icon={<Scissors size={28} />}
      iconColor="bg-red-500/10 text-red-400"
      result={result}
      onReset={() => {
        source.clear();
        clearResult();
      }}
      onBack={clearResult}
      wide={file !== null}
    >
      <PdfPicker
        source={source}
        onChoose={() => source.choose((opened) => setFiles([[1, opened.info.page_count]]))}
        prompt="选择要分割的 PDF 文件"
        iconColor="bg-red-500/10 text-red-400"
      />
      {file && (
        <>
          <ToolBar>
            <PageTextInput
              key={file.path}
              label="每个文件的页面范围"
              placeholder="点击新文件的第一页，或输入范围，例如 1-3, 4-6"
              value={files}
              format={formatRanges}
              parse={(text) => parseSplit(text, pageCount)}
              onChange={setFiles}
              onInvalid={setInvalidText}
            />
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setFiles(allPages(pageCount).map((page) => [page, page]))}
            >
              每页一个文件
            </Button>
            <Button
              size="sm"
              onClick={handleSplit}
              loading={loading}
              disabled={files.length === 0 || invalidText}
              icon={<Scissors size={18} />}
            >
              分割为 {files.length} 个文件
            </Button>
            <p className="w-full text-xs text-zinc-500">
              {unused.length > 0 && !invalidText ? (
                <span className="text-amber-400">第 {formatPages(unused)} 页不会写入任何文件</span>
              ) : (
                '点击一页，从这一页开始新文件；再点一次取消'
              )}
            </p>
          </ToolBar>
          <PageGrid
            key={file.path}
            thumbnails={file.thumbnails}
            pages={allPages(pageCount)}
            highlight="bg-red-500/10 border-red-500"
            isHighlighted={(page) => fileStartingAt.has(page)}
            isDimmed={(page) => unusedSet.has(page)}
            badgeOf={(page) =>
              fileStartingAt.has(page) && (
                <span className="absolute -top-2 left-2 rounded-md bg-red-500 px-1.5 py-0.5 text-xs font-medium text-white">
                  文件 {fileStartingAt.get(page)}
                </span>
              )
            }
            describe={(page) => `第 ${page} 页`}
            onPageClick={(page) => setFiles(toggleCut(files, page))}
          />
        </>
      )}
    </ToolPage>
  );
}

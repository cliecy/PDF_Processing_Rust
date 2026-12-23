import { useState } from 'react';
import { FileOutput } from 'lucide-react';
import Button from '../components/Button';
import PageGrid from '../components/PageGrid';
import PageTextInput from '../components/PageTextInput';
import PdfPicker from '../components/PdfPicker';
import ToolBar from '../components/ToolBar';
import ToolPage from '../components/ToolPage';
import { usePageSelection } from '../hooks/usePageSelection';
import { usePdfFile } from '../hooks/usePdfFile';
import { useProcess } from '../hooks/useProcess';
import { useTauri } from '../hooks/useTauri';
import { allPages, formatPages, parseSelection } from '../lib/pageRanges';

export default function ExtractPages() {
  const source = usePdfFile();
  const { file } = source;
  const { pages, selected, setPages, click } = usePageSelection();
  const [invalidText, setInvalidText] = useState(false);
  const { loading, result, start, clearResult } = useProcess();
  const { extractPages, selectOutputFile } = useTauri();
  const pageCount = file?.info.page_count ?? 0;

  const handleExtract = () =>
    start(async () => {
      const outputPath = file && (await selectOutputFile('extracted.pdf'));
      return outputPath ? extractPages(file, pages, outputPath) : null;
    });

  return (
    <ToolPage
      title="提取页面"
      description="从 PDF 中提取指定页面"
      icon={<FileOutput size={28} />}
      iconColor="bg-amber-500/10 text-amber-400"
      result={result}
      onReset={() => {
        source.clear();
        setPages([]);
        clearResult();
      }}
      onBack={clearResult}
      wide={file !== null}
    >
      <PdfPicker
        source={source}
        onChoose={() => source.choose(() => setPages([]))}
        prompt="选择要处理的 PDF 文件"
        iconColor="bg-amber-500/10 text-amber-400"
      />
      {file && (
        <>
          <ToolBar>
            <PageTextInput
              key={file.path}
              label="要提取的页面"
              placeholder="点击页面，或输入页码，例如 1-3, 5"
              value={pages}
              format={formatPages}
              parse={(text) => parseSelection(text, pageCount)}
              onChange={setPages}
              onInvalid={setInvalidText}
            />
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setPages(pages.length > 0 ? [] : allPages(pageCount))}
            >
              {pages.length > 0 ? '清空' : '全选'}
            </Button>
            <Button
              size="sm"
              onClick={handleExtract}
              loading={loading}
              disabled={pages.length === 0 || invalidText}
              icon={<FileOutput size={18} />}
            >
              提取选中的 {pages.length} 页
            </Button>
          </ToolBar>
          <PageGrid
            key={file.path}
            thumbnails={file.thumbnails}
            pages={allPages(pageCount)}
            highlight="bg-amber-500/20 border-amber-500"
            isHighlighted={(page) => selected.has(page)}
            describe={(page) => `第 ${page} 页`}
            onPageClick={click}
          />
        </>
      )}
    </ToolPage>
  );
}

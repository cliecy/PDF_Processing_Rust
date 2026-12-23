import { useState } from 'react';
import { Trash2 } from 'lucide-react';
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

export default function DeletePages() {
  const source = usePdfFile();
  const { file } = source;
  const { pages, selected, setPages, click } = usePageSelection();
  const [invalidText, setInvalidText] = useState(false);
  const { loading, result, start, clearResult } = useProcess();
  const { deletePages, selectOutputFile } = useTauri();
  const pageCount = file?.info.page_count ?? 0;
  const allSelected = pageCount > 0 && pages.length === pageCount;

  const handleDelete = () =>
    start(async () => {
      const outputPath = file && (await selectOutputFile('modified.pdf'));
      return outputPath ? deletePages(file, pages, outputPath) : null;
    });

  return (
    <ToolPage
      title="删除页面"
      description="从 PDF 中删除指定页面"
      icon={<Trash2 size={28} />}
      iconColor="bg-rose-500/10 text-rose-400"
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
        iconColor="bg-rose-500/10 text-rose-400"
      />
      {file && (
        <>
          <ToolBar>
            <PageTextInput
              key={file.path}
              label="要删除的页面"
              placeholder="点击页面，或输入页码，例如 1-3, 5"
              value={pages}
              format={formatPages}
              parse={(text) => parseSelection(text, pageCount)}
              onChange={setPages}
              onInvalid={setInvalidText}
            />
            {pages.length > 0 && (
              <Button variant="ghost" size="sm" onClick={() => setPages([])}>
                清空
              </Button>
            )}
            <Button
              variant="danger"
              size="sm"
              onClick={handleDelete}
              loading={loading}
              disabled={pages.length === 0 || allSelected || invalidText}
              icon={<Trash2 size={18} />}
            >
              删除选中的 {pages.length} 页
            </Button>
            {allSelected && (
              <p className="w-full text-xs text-red-400">不能删除全部页面，请至少保留 1 页</p>
            )}
          </ToolBar>
          <PageGrid
            key={file.path}
            thumbnails={file.thumbnails}
            pages={allPages(pageCount)}
            highlight="bg-rose-500/20 border-rose-500"
            isHighlighted={(page) => selected.has(page)}
            isDimmed={(page) => selected.has(page)}
            describe={(page) => `第 ${page} 页`}
            onPageClick={click}
          />
        </>
      )}
    </ToolPage>
  );
}

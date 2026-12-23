import { useState } from 'react';
import { RotateCcw, RotateCw } from 'lucide-react';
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

export default function RotatePdf() {
  const source = usePdfFile();
  const { file } = source;
  const { pages, selected, setPages, click } = usePageSelection();
  const [invalidText, setInvalidText] = useState(false);
  // Clockwise degrees by page. Not limited to 360, so that pictures always turn the short way.
  const [turns, setTurns] = useState<Record<number, number>>({});
  const { loading, result, start, clearResult } = useProcess();
  const { rotatePages, selectOutputFile } = useTauri();
  const pageCount = file?.info.page_count ?? 0;

  const rotations = Object.entries(turns)
    .map(([page, degrees]): [number, number] => [Number(page), ((degrees % 360) + 360) % 360])
    .filter(([, degrees]) => degrees !== 0);

  const reset = () => {
    setPages([]);
    setTurns({});
  };

  const turn = (degrees: number) => {
    const next = { ...turns };
    for (const page of pages.length > 0 ? pages : allPages(pageCount)) {
      next[page] = (next[page] ?? 0) + degrees;
    }
    setTurns(next);
  };

  const handleSave = () =>
    start(async () => {
      const outputPath = file && (await selectOutputFile('rotated.pdf'));
      return outputPath ? rotatePages(file, rotations, outputPath) : null;
    });

  return (
    <ToolPage
      title="旋转页面"
      description="旋转 PDF 页面方向"
      icon={<RotateCw size={28} />}
      iconColor="bg-blue-500/10 text-blue-400"
      result={result}
      onReset={() => {
        source.clear();
        reset();
        clearResult();
      }}
      onBack={clearResult}
      wide={file !== null}
    >
      <PdfPicker
        source={source}
        onChoose={() => source.choose(reset)}
        prompt="选择要处理的 PDF 文件"
        iconColor="bg-blue-500/10 text-blue-400"
      />
      {file && (
        <>
          <ToolBar>
            <PageTextInput
              key={file.path}
              label="要旋转的页面"
              placeholder="全部页面（点击页面或输入页码可只选一部分）"
              value={pages}
              format={formatPages}
              parse={(text) => parseSelection(text, pageCount)}
              onChange={setPages}
              onInvalid={setInvalidText}
            />
            <Button
              variant="secondary"
              size="sm"
              onClick={() => turn(-90)}
              disabled={invalidText}
              icon={<RotateCcw size={18} />}
            >
              左转
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => turn(90)}
              disabled={invalidText}
              icon={<RotateCw size={18} />}
            >
              右转
            </Button>
            <Button
              size="sm"
              onClick={handleSave}
              loading={loading}
              disabled={rotations.length === 0}
            >
              保存旋转的 {rotations.length} 页
            </Button>
          </ToolBar>
          <PageGrid
            key={file.path}
            thumbnails={file.thumbnails}
            pages={allPages(pageCount)}
            highlight="bg-blue-500/20 border-blue-500"
            isHighlighted={(page) => selected.has(page)}
            rotationOf={(page) => turns[page] ?? 0}
            describe={(page) => `第 ${page} 页`}
            onPageClick={click}
          />
        </>
      )}
    </ToolPage>
  );
}

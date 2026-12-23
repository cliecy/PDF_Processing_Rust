import { useState } from 'react';
import { ListOrdered } from 'lucide-react';
import Button from '../components/Button';
import PageGrid from '../components/PageGrid';
import PageTextInput from '../components/PageTextInput';
import PdfPicker from '../components/PdfPicker';
import ToolBar from '../components/ToolBar';
import ToolPage from '../components/ToolPage';
import { usePdfFile } from '../hooks/usePdfFile';
import { useProcess } from '../hooks/useProcess';
import { useTauri } from '../hooks/useTauri';
import { allPages, formatPages, moveItem, parseOrder } from '../lib/pageRanges';

export default function ReorderPages() {
  const source = usePdfFile();
  const { file } = source;
  const [order, setOrder] = useState<number[]>([]);
  const [invalidText, setInvalidText] = useState(false);
  const { loading, result, start, clearResult } = useProcess();
  const { reorderPages, selectOutputFile } = useTauri();
  const pageCount = file?.info.page_count ?? 0;
  const changed = order.some((page, index) => page !== index + 1);

  const handleSave = () =>
    start(async () => {
      const outputPath = file && (await selectOutputFile('reordered.pdf'));
      return outputPath ? reorderPages(file, order, outputPath) : null;
    });

  return (
    <ToolPage
      title="页面重排"
      description="调整 PDF 页面的先后顺序"
      icon={<ListOrdered size={28} />}
      iconColor="bg-cyan-500/10 text-cyan-400"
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
        onChoose={() => source.choose((opened) => setOrder(allPages(opened.info.page_count)))}
        prompt="选择要重新排序的 PDF 文件"
        iconColor="bg-cyan-500/10 text-cyan-400"
      />
      {file && (
        <>
          <ToolBar>
            <PageTextInput
              key={file.path}
              label="新的页面顺序"
              placeholder="拖动页面，或输入新顺序，例如 3, 1-2"
              value={order}
              format={formatPages}
              parse={(text) => parseOrder(text, pageCount)}
              onChange={setOrder}
              onInvalid={setInvalidText}
            />
            {changed && (
              <Button variant="ghost" size="sm" onClick={() => setOrder(allPages(pageCount))}>
                恢复原顺序
              </Button>
            )}
            <Button
              size="sm"
              onClick={handleSave}
              loading={loading}
              disabled={!changed || invalidText}
              icon={<ListOrdered size={18} />}
            >
              保存新顺序
            </Button>
          </ToolBar>
          <PageGrid
            key={file.path}
            thumbnails={file.thumbnails}
            pages={order}
            describe={(page) => `原第 ${page} 页，拖动或按左右方向键移动`}
            onMove={(from, gap) => setOrder(moveItem(order, from, gap))}
          />
        </>
      )}
    </ToolPage>
  );
}

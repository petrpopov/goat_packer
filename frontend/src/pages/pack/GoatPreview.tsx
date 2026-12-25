import FileDrop from '@/components/FileDrop';
import { tr } from '@/i18n';
import PlateDemo from '../portal/PlateDemo';
import { PortalLink } from '../portal/PortalFrame';
import { sampleHref } from './packSamples';

interface PreviewProps {
  printer?: string | null;
  onFileChange: (file: File) => void;
}

export default function GoatPreview({ printer, onFileChange }: PreviewProps) {
  return (
    <div className="work">
      <aside className="form-col">
        <FileDrop file={null} onFileChange={(file) => file && onFileChange(file)} allowStl />
        <PortalLink className="btn sample-action" href={sampleHref('tag', printer)}>
          {tr('Плоский брелок')}
          <span>{tr('Упаковать и скачать 3MF')}</span>
        </PortalLink>
      </aside>
      <section className="main-col">
        <header className="sample-heading">
          <h1>{tr('Коза с поддержками')}</h1>
          <p>{tr('Готовая раскладка для просмотра. Для экспорта 3MF выберите брелок или свой файл.')}</p>
        </header>
        <PlateDemo workspace />
      </section>
    </div>
  );
}

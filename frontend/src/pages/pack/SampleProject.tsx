import FileDrop from '@/components/FileDrop';
import { tr } from '@/i18n';
import PlateDemo from '../portal/PlateDemo';
import { PortalLink } from '../portal/PortalFrame';
import { sampleHref } from './packSamples';

interface SampleProps {
  printer?: string | null;
}

export function TagSampleLink({ printer }: SampleProps) {
  return (
    <PortalLink className="btn sample-action" href={sampleHref('tag', printer)}>
      {tr('Плоский брелок')}
      <span>{tr('Упаковать и скачать 3MF')}</span>
    </PortalLink>
  );
}

export default function SampleProject({ printer }: SampleProps) {
  return (
    <div className="sample-projects">
      <h1>{tr('Примеры')}</h1>
      <PortalLink className="btn sample-action" href={sampleHref('goat', printer)}>
        {tr('Коза с поддержками')}
        <span>{tr('Сравнить раскладки')}</span>
      </PortalLink>
      <TagSampleLink printer={printer} />
    </div>
  );
}

export function GoatPreview({ printer, onFileChange }: SampleProps & { onFileChange: (file: File) => void }) {
  return (
    <div className="work">
      <aside className="form-col">
        <FileDrop file={null} onFileChange={(file) => file && onFileChange(file)} allowStl />
        <TagSampleLink printer={printer} />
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

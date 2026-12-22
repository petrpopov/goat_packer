import { tr } from '@/i18n';
import Icon from './Icon';

const repository = 'https://github.com/petrpopov/goat_packer';
const revision = typeof __GOAT_BUILD__ === 'undefined' ? '' : __GOAT_BUILD__.commit;
export const source = /^[a-f0-9]{7,40}$/i.test(revision) ? `${repository}/tree/${revision}` : repository;

export default function ProjectLinks({ notices = false }: { notices?: boolean }) {
  const codeLabel = tr('Исходный код на GitHub');
  const licenseLabel = tr('Лицензия GNU GPL версии 3');
  return (
    <div className="project-links">
      <a href={source} target="_blank" rel="noopener noreferrer" aria-label={codeLabel} title={codeLabel}>
        <Icon name="code" /><span>GitHub</span>
      </a>
      <a href="/LICENSE.txt" target="_blank" rel="license noopener noreferrer" aria-label={licenseLabel} title={licenseLabel}>
        <Icon name="file" /><span>GPL-3.0</span>
      </a>
      {notices && <a href="/THIRD-PARTY.txt" target="_blank" rel="noopener noreferrer">{tr('Сторонние компоненты')}</a>}
    </div>
  );
}

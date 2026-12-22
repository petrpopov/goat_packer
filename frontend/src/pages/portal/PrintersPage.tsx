import { useState } from 'react';
import { tr } from '@/i18n';
import Icon from '@/components/Icon';
import { groupPrinters } from '@/utils/printers';
import { PortalLink } from './PortalFrame';

function normalize(s: string) {
  return s.toLowerCase().replace(/[^a-z0-9а-яё]/g, '');
}

function Printer({ item }: { item: PrinterDirectoryEntry }) {
  return (
    <details className="printer-row">
      <summary>
        <span>
          {item.name}
          {item.tested && (
            <b title={tr('Проверено на принтере')}>
              <Icon name="check" size={17} />
            </b>
          )}
        </span>
        <span className="mono">
          {item.width} × {item.depth} {tr('мм')}
        </span>
        <Icon name="chevron-down" size={18} />
      </summary>
      <div>
        <dl>
          <div>
            <dt>{tr('Отступ от края')}</dt>
            <dd>
              {item.margin} {tr('мм')}
            </dd>
          </div>
          <div>
            <dt>{tr('Запретные зоны')}</dt>
            <dd>{item.exclusions}</dd>
          </div>
          <div>
            <dt>{tr('Участки линии прочистки')}</dt>
            <dd>{item.purge || tr('Нет данных')}</dd>
          </div>
        </dl>
        {item.round && (
          <p>{tr('Для круглого стола пакер использует вписанный квадрат. В проекте остаётся круглый стол.')}</p>
        )}
        <p>
          {item.tested
            ? tr('Проверено на принтере')
            : item.preview
              ? tr('Проверили упаковку в браузере. Полную проверку нарезки профиль не прошёл.')
              : tr('Автоматическая проверка на тестовой модели. Без подробных испытаний на принтере.')}
        </p>
        <a
          href={'https://github.com/petrpopov/goat_packer/blob/master/profiles/' + item.path}
          target="_blank"
          rel="noopener noreferrer"
        >
          {tr('Профиль на GitHub')}
        </a>
      </div>
    </details>
  );
}

export default function PrintersPage() {
  const [query, setQuery] = useState('');
  const [brand, setBrand] = useState(() => {
    const initial = new URLSearchParams(typeof location === 'undefined' ? '' : location.search).get('brand');
    return __PRINTER_BRANDS__.find(([name]) => name === initial)?.[0] ?? '';
  });
  const choose = (next: string) => {
    setBrand(next);
    history.replaceState(history.state, '', next ? '/printers?brand=' + encodeURIComponent(next) : '/printers');
  };
  const keywords = query.toLowerCase().split(/\s+/).map(normalize).filter(Boolean);
  const items = __PRINTER_ROWS__.filter(
    (p) => (!brand || p.vendor === brand) && keywords.every((word) => normalize(p.vendor + ' ' + p.name).includes(word))
  );
  return (
    <section className="directory">
      <PortalLink className="quiet-link" href="/#printers">
        ← {tr('На главную')}
      </PortalLink>
      <h1>{tr('Профили принтеров')}</h1>
      <p>{tr('Для 3MF пакер определяет принтер по настройкам проекта. Для STL выберите модель принтера сами.')}</p>
      <aside className="tested-printers">
        <h2>{tr('Подробно проверил на своих принтерах')}</h2>
        <ul>
          {__PRINTER_ROWS__
            .filter((p) => p.tested)
            .sort((a, b) => Number(b.vendor === 'Snapmaker') - Number(a.vendor === 'Snapmaker'))
            .map(({ name }) => (
              <li key={name}>
                <Icon name="check" size={20} />
                {name}
              </li>
            ))}
        </ul>
        <p>
          {tr(
            'Остальные модели пакер поддерживает, но я не проверял их так же подробно. Перед печатью проверьте нарезку в слайсере.'
          )}
        </p>
      </aside>
      <div className="directory-filters">
        <input
          type="search"
          aria-label={tr('Поиск по модели')}
          placeholder={tr('Найти принтер, например X-Plus 5')}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <select aria-label={tr('Производитель')} value={brand} onChange={(e) => choose(e.target.value)}>
          <option value="">{tr('Все производители')}</option>
          {__PRINTER_BRANDS__.map(([name, count]) => (
            <option value={name} key={name}>
              {name} ({count})
            </option>
          ))}
        </select>
      </div>
      <div className="directory-count">
        <span role="status">{tr('Профили: {0} из {1}', items.length, __PRINTER_ROWS__.length)}</span>
        {(brand || query) && (
          <button
            className="link"
            onClick={() => {
              choose('');
              setQuery('');
            }}
          >
            {tr('Сбросить фильтры')}
          </button>
        )}
      </div>
      {items.length > 0 ? (
        <p>
          {tr('Рядом с моделью — размеры области раскладки. Откройте профиль, чтобы посмотреть отступы и ограничения.')}
        </p>
      ) : (
        <p>{tr('Нет совпадений. Проверьте название модели или выберите другого производителя.')}</p>
      )}
      {groupPrinters(items).map(({ vendor, items }) => (
        <section key={vendor} className="directory-group">
          <h2>{vendor}</h2>
          <div>
            {items.map((item) => (
              <Printer item={item} key={item.path} />
            ))}
          </div>
        </section>
      ))}
    </section>
  );
}

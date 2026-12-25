import Icon from '@/components/Icon';
import { tr } from '@/i18n';
import { PortalLink } from './PortalFrame';

export function brandSlug(vendor: string): string {
  return vendor.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
}

const TESTED_PRINTERS = [
  { id: 'snapmaker_u1', name: 'Snapmaker U1' },
  { id: 'p1s', name: 'Bambu Lab P1S' },
  { id: 'bambu_a2l', name: 'Bambu Lab A2L' },
] as const;

export default function PrinterOverview({
  brands = typeof __PRINTER_BRANDS__ === 'undefined' ? [] : __PRINTER_BRANDS__,
}) {
  const total = brands.reduce((n, [, count]) => n + count, 0);
  return (
    <section id="printers" className="portal-section editorial printer-overview">
      <div>
        <h2>{tr('Поддерживаемые принтеры')}</h2>
        <p>{tr('Профилей: {0} · Производителей: {1}', total, brands.length)}</p>
        <p className="tested-note">
          {tr('Подробно проверены на реальных тиражах:')}
        </p>
        <div className="tested-printers">
          {TESTED_PRINTERS.map((p) => (
            <PortalLink key={p.id} className="tested-chip" href={`/pack?printer=${encodeURIComponent(p.id)}`}>
              {p.name}
              <Icon name="arrow-right" size={14} />
            </PortalLink>
          ))}
        </div>
        <PortalLink className="tool-link" href="/printers">
          {tr('Найти свой принтер')} <Icon name="arrow-right" />
        </PortalLink>
      </div>
      <div className="printer-brands">
        {brands.map(([vendor, count]) => (
          <PortalLink key={vendor} href={`/printers/${brandSlug(vendor)}`}>
            <span>{vendor}</span>
            <span className="mono">{count}</span>
            <Icon name="arrow-right" size={17} />
          </PortalLink>
        ))}
      </div>
    </section>
  );
}

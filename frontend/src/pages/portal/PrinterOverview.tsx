import Icon from '@/components/Icon';
import { tr } from '@/i18n';
import { PortalLink } from './PortalFrame';

export default function PrinterOverview({
  brands = typeof __PRINTER_BRANDS__ === 'undefined' ? [] : __PRINTER_BRANDS__,
}) {
  const total = brands.reduce((n, [, count]) => n + count, 0);
  return (
    <section id="printers" className="portal-section editorial printer-overview">
      <div>
        <h2>{tr('Поддерживаемые принтеры')}</h2>
        <p>{tr('Профилей: {0} · Производителей: {1}', total, brands.length)}</p>
        <PortalLink className="tool-link" href="/printers">
          {tr('Все профили')} <Icon name="arrow-right" />
        </PortalLink>
      </div>
      <div className="printer-brands">
        {brands.map(([vendor, count]) => (
          <PortalLink key={vendor} href={'/printers?brand=' + encodeURIComponent(vendor)}>
            <span>{vendor}</span>
            <span className="mono">{count}</span>
            <Icon name="arrow-right" size={17} />
          </PortalLink>
        ))}
      </div>
    </section>
  );
}

import { tr } from '@/i18n';

function Nesting() {
  return (
    <svg viewBox="0 0 264 108" aria-hidden="true">
      <g fill="none" stroke="currentColor" strokeDasharray="3 4" opacity=".45">
        <rect x="14" y="18" width="66" height="76" />
        <rect x="92" y="18" width="66" height="76" />
      </g>
      <text x="14" y="12" fontSize="9.5" fontFamily="var(--font-mono)" fill="currentColor" opacity=".75">
        Auto Arrange
      </text>
      <text x="260" y="12" textAnchor="end" fontSize="9.5" fontFamily="var(--font-mono)" fill="var(--accent)" fontWeight="600">
        Goat Packer
      </text>
      <g strokeWidth="1.8" strokeLinejoin="round">
        <path
          d="M22 20h12q6 0 6 6v42h32q6 0 6 6v12q0 6-6 6H22q-6 0-6-6V26q0-6 6-6Z"
          fill="var(--accent-soft)"
          stroke="var(--hero-color)"
        />
        <path
          d="M100 20h50q6 0 6 6v60q0 6-6 6h-12q-6 0-6-6V44H98q-6 0-6-6V26q0-6 6-6Z"
          fill="var(--accent-2-soft)"
          stroke="var(--accent-2)"
          transform="translate(-47 0)"
        />
        <g fill="none" stroke="currentColor">
          <path d="M180 57h-47l8-8m-8 8 8 8" />
        </g>
      </g>
      <text x="260" y="96" textAnchor="end" fontSize="11" fontFamily="var(--font-mono)" fill="var(--accent)" fontWeight="600">
        44 → 52 (+18%)
      </text>
    </svg>
  );
}

function Supports() {
  return (
    <svg viewBox="0 0 248 108" aria-hidden="true">
      <text x="8" y="12" fontSize="9.5" fontFamily="var(--font-mono)" fill="var(--accent-2)" fontWeight="600">
        Tree Hybrid
      </text>
      <path d="M8 94h194" stroke="currentColor" strokeWidth="1.5" />
      <g fill="var(--accent-2-soft)" stroke="var(--accent-2)" strokeWidth="1.6" strokeLinejoin="round">
        <path d="M72 93l10-17-16-18-3-15h8l4 12 13 10 5-12h8l-5 25 9 15Z" />
        <path d="M91 93l12-18 5-24h7l-2 17 13-7 5-12h7l-3 17-17 13 6 14Z" />
      </g>
      <g stroke="var(--hero-color)" strokeWidth="1.8" fill="var(--accent-soft)" strokeLinejoin="round">
        <path d="M22 93V25q0-8 8-8h57v21H50v55Z" />
        <path d="M149 93V44H93V23h76q8 0 8 8v62Z" />
      </g>
    </svg>
  );
}

function Window() {
  return (
    <svg viewBox="0 0 248 108" aria-hidden="true">
      <text x="11" y="16" fontSize="9.5" fontFamily="var(--font-mono)" fill="currentColor" opacity=".8">
        08:00
      </text>
      <text x="108" y="16" fontSize="9.5" fontFamily="var(--font-mono)" fill="currentColor" opacity=".8">
        22:00
      </text>
      <text x="184" y="16" fontSize="9.5" fontFamily="var(--font-mono)" fill="var(--accent-2)" fontWeight="600">
        08:00 +1d
      </text>
      <path d="M11 84h198m-198-5v10m99-10v10m99-10v10" stroke="currentColor" fill="none" strokeWidth="1.4" />
      {[0, 1, 2].map((n) => (
        <rect
          key={n}
          x={14 + 32 * n}
          y="42"
          width="27"
          height="24"
          rx="3"
          fill="var(--accent-soft)"
          stroke="var(--hero-color)"
          strokeWidth="1.7"
        />
      ))}
      <rect
        x="113"
        y="42"
        width="92"
        height="24"
        rx="3"
        fill="var(--accent-2-soft)"
        stroke="var(--accent-2)"
        strokeWidth="1.7"
      />
      <text x="122" y="58" fontSize="9.5" fontFamily="var(--font-mono)" fill="var(--text)">
        Night batch
      </text>
    </svg>
  );
}

export default function Benefits() {
  return (
    <section className="portal-section benefits" id="benefits">
      <div className="section-heading">
        <h2>{tr('Почему на стол помещается больше, чем в Auto Arrange')}</h2>
        <span className="hero-badge">{tr('44 → 52 (+18%) · Snapmaker U1')}</span>
      </div>
      <p className="benefit-intro">
        {tr(
          'Встроенный Auto Arrange в слайсерах часто оставляет пустоты вокруг фигурок и брелоков. Goat Packer поворачивает копии по реальному контуру и учитывает форму поддержек на разной высоте.'
        )}
      </p>
      <div className="benefit-grid">
        <article>
          <Nesting />
          <h3>{tr('Плотная раскладка по контуру')}</h3>
          <p>
            {tr(
              'Вместо прямоугольной рамки используется точный 2D-силуэт: выступ одной детали входит в выемку другой (например, 52 копии вместо 44 вручную на Snapmaker U1).'
            )}
          </p>
        </article>
        <article>
          <Supports />
          <h3>{tr('Место для поддержек')}</h3>
          <p>
            {tr(
              'Пакер прогнозирует форму древовидных поддержек на разной высоте. Ветви могут сближаться, не слипаясь с соседними деталями.'
            )}
          </p>
        </article>
        <article>
          <Window />
          <h3>{tr('Расписание на сутки для фермы')}</h3>
          <p>
            {tr(
              'Укажите, когда вы можете менять стол (например, 08:00–22:00). Планировщик подберёт размер партий так, чтобы ночью не пришлось вставать к принтеру.'
            )}
          </p>
        </article>
      </div>
      <p className="hero-disclaimer">
        {tr(
          'Замерено на ряде реальных моделей (например, 44 → 52, +18% на Snapmaker U1); итоговый прирост зависит от формы детали, поддержек и зазоров и не гарантирован для каждой модели.'
        )}
      </p>
    </section>
  );
}

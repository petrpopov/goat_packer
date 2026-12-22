import { tr } from '@/i18n';

// Explanatory diagrams, not a simulator or invented slicer benchmark.
function Nesting() {
  return (
    <svg viewBox="0 0 248 102" aria-hidden="true">
      <g fill="none" stroke="currentColor" strokeDasharray="3 4" opacity=".45">
        <rect x="14" y="12" width="70" height="78" />
        <rect x="95" y="12" width="70" height="78" />
      </g>
      <g strokeWidth="1.8" strokeLinejoin="round">
        <path
          d="M22 14h12q6 0 6 6v44h36q6 0 6 6v12q0 6-6 6H22q-6 0-6-6V20q0-6 6-6Z"
          fill="var(--accent-soft)"
          stroke="var(--hero-color)"
        />
        <path
          d="M103 14h54q6 0 6 6v62q0 6-6 6h-12q-6 0-6-6V38h-36q-6 0-6-6V20q0-6 6-6Z"
          fill="var(--accent-2-soft)"
          stroke="var(--accent-2)"
          transform="translate(-49 0)"
        />
        <g fill="none" stroke="currentColor">
          <circle cx="28" cy="76" r="4" />
          <circle cx="102" cy="26" r="4" />
          <path d="M178 51h-49l8-8m-8 8 8 8" />
        </g>
      </g>
    </svg>
  );
}

function Supports() {
  return (
    <svg viewBox="0 0 248 102" aria-hidden="true">
      <path d="M8 90h194" stroke="currentColor" strokeWidth="1.5" />
      <g fill="var(--accent-2-soft)" stroke="var(--accent-2)" strokeWidth="1.6" strokeLinejoin="round">
        <path d="M72 89l10-17-16-18-3-15h8l4 12 13 10 5-12h8l-5 25 9 15Z" />
        <path d="M91 89l12-18 5-24h7l-2 17 13-7 5-12h7l-3 17-17 13 6 14Z" />
      </g>
      <g stroke="var(--hero-color)" strokeWidth="1.8" fill="var(--accent-soft)" strokeLinejoin="round">
        <path d="M22 89V21q0-8 8-8h57v21H50v55Z" />
        <path d="M149 89V40H93V19h76q8 0 8 8v62Z" />
      </g>
    </svg>
  );
}
function Window() {
  return (
    <svg viewBox="0 0 248 102" aria-hidden="true">
      <g stroke="currentColor" fill="none" strokeWidth="1.5">
        <circle cx="23" cy="22" r="7" />
        <path d="M23 9v3m0 20v3M10 22h3m20 0h3m-22-9 2 2m14 14 2 2m-18 0 2-2m14-14 2-2" />
        <path d="M185 12a11 11 0 1 0 14 14 12 12 0 0 1-14-14ZM11 80h194m-182-5v10m164-10v10" />
      </g>
      {[0, 1, 2].map((n) => (
        <rect
          key={n}
          x={14 + 32 * n}
          y="46"
          width="27"
          height="21"
          rx="3"
          fill="var(--accent-soft)"
          stroke="var(--hero-color)"
          strokeWidth="1.7"
        />
      ))}
      <rect
        x="110"
        y="46"
        width="87"
        height="21"
        rx="3"
        fill="var(--accent-2-soft)"
        stroke="var(--accent-2)"
        strokeWidth="1.7"
      />
    </svg>
  );
}

export default function Benefits() {
  return (
    <section className="portal-section benefits" id="benefits">
      <h2>{tr('Чем Goat Packer отличается от Auto Arrange?')}</h2>
      <p className="benefit-intro">
        {tr(
          'Auto Arrange — автоматическая расстановка деталей, встроенная в слайсеры 3D-печати. Она часто оставляет пустоты между деталями сложной формы. Goat Packer учитывает контур каждой детали и ищет место для дополнительных копий.'
        )}
      </p>
      <div className="benefit-grid">
        <article>
          <Nesting />
          <h3>{tr('Плотная раскладка')}</h3>
          <p>
            {tr(
              'Вы задаёте зазор. Пакер поворачивает детали так, чтобы выступ одной вошёл в выемку другой.'
            )}
          </p>
        </article>
        <article>
          <Supports />
          <h3>{tr('Место для поддержек')}</h3>
          <p>
            {tr(
              'Пакер прогнозирует форму древовидных поддержек на разной высоте. Ветви могут касаться друг друга, но не соседних деталей.'
            )}
          </p>
        </article>
        <article>
          <Window />
          <h3>{tr('Расписание на сутки')}</h3>
          <p>
            {tr(
              'Укажите, когда вы можете менять стол. Планировщик подберёт размер партий так, чтобы ночью не пришлось вставать к принтеру.'
            )}
          </p>
        </article>
      </div>
    </section>
  );
}

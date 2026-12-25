import { useId, useRef, useState } from 'react';
import { tr } from '@/i18n';
import { pluralRu } from '@/utils/format';
import Icon from '@/components/Icon';
import { plates, type PlateExample } from './plates';

type Mode = 'single' | 'packed' | 'empty';
const elevation = (33 * Math.PI) / 180;
const tilt = Math.sin(elevation);
const height = Math.cos(elevation);
const face = (angle: number) => '/showcase/' + (((Math.round(angle / 10) % 36) + 36) % 36) + '.webp';

// All dimensions remain in printer coordinates until the last transform. In particular,
// the printable rectangle is not the perimeter of the removable sheet.
export function Plate({ angle, example, empty = false }: { angle: number; example: PlateExample; empty?: boolean }) {
  const id = useId();
  const url = (suffix: string) => 'url(#' + id + suffix + ')';
  const { bed, cx, cy, scale, copies, tower, purge, rotations } = example;
  const { usable, area } = bed;
  const outline = bed.plate.map(([x, y]) => x + ',' + y).join(' ');
  const [tx, ty, tw, td] = tower;
  const c = Math.cos((angle * Math.PI) / 180),
    s = Math.sin((angle * Math.PI) / 180);
  const items = (empty ? [] : copies)
    .map(([x, y, a], index) => ({
      x: (x - cx) * c - (y - cy) * s,
      y: -((x - cx) * s + (y - cy) * c) * tilt,
      a,
      index,
    }))
    .sort((a, b) => a.y - b.y);
  const matrix = 'scale(1 ' + -tilt + ') rotate(' + angle + ') translate(' + -cx + ' ' + -cy + ')';
  return (
    <g transform={'translate(207 ' + (empty ? 144 : 157) + ') scale(' + scale + ')'}>
      <defs>
        <linearGradient id={id + 'plate'} x1="0" x2="1" y1="0" y2="1">
          <stop stopColor="#18222e" />
          <stop offset=".55" stopColor="#394a5d" />
          <stop offset="1" stopColor="#19232d" />
        </linearGradient>
        <linearGradient id={id + 'edge'}>
          <stop stopColor="#899199" />
          <stop offset=".22" stopColor="#49576a" />
          <stop offset=".7" stopColor="#141e2e" />
          <stop offset="1" stopColor="#697784" />
        </linearGradient>
        <radialGradient id={id + 'shade'}>
          <stop stopColor="#020710" stopOpacity=".92" />
          <stop offset=".68" stopColor="#020710" stopOpacity=".54" />
          <stop offset="1" stopColor="#020710" stopOpacity="0" />
        </radialGradient>
        <pattern id={id + 'grid'} width="15" height="15" patternUnits="userSpaceOnUse">
          <path d="M0 15V0H15" fill="none" stroke="#bdd5e7" strokeWidth=".46" opacity=".53" />
        </pattern>
        <pattern id={id + 'excluded'} width="5" height="5" patternUnits="userSpaceOnUse">
          <path d="M0 0L5 5" stroke="#ff9764" strokeWidth="1.5" />
        </pattern>
        <filter id={id + 'blur'} x="-50%" y="-50%" width="200%" height="200%">
          <feGaussianBlur stdDeviation="9" />
        </filter>
        <polygon id={id + 'sheet'} points={outline} />
        <clipPath id={id + 'clip'}>
          <use href={'#' + id + 'sheet'} />
        </clipPath>
        {!empty &&
          rotations.map((a) => (
            <image key={a} id={id + a} href={face(angle + a)} x="-30" y={-30 - 22 * height} width="60" height="60" />
          ))}
      </defs>
      <g transform="translate(0 13)" filter={url('blur')} opacity=".34">
        <use href={'#' + id + 'sheet'} transform={matrix} fill="#030810" />
      </g>
      {[3, 2, 1].map((offset) => (
        <g key={offset} transform={'translate(0 ' + offset + ')'}>
          <use href={'#' + id + 'sheet'} transform={matrix} fill={url('edge')} stroke={url('edge')} strokeWidth=".9" />
        </g>
      ))}
      <g transform={matrix}>
        <use href={'#' + id + 'sheet'} fill={url('plate')} stroke="#aab7bf" strokeWidth=".8" />
        <g clipPath={url('clip')}>
          <rect
            x={usable.x0}
            y={usable.y0}
            width={usable.x1 - usable.x0}
            height={usable.y1 - usable.y0}
            fill={url('grid')}
            stroke="#879aaa"
            strokeWidth=".45"
          />
          {bed.exclusions.map(({ x0, y0, x1, y1 }, i) => (
            <rect
              key={i}
              x={x0}
              y={y0}
              width={x1 - x0}
              height={y1 - y0}
              fill={url('excluded')}
              stroke="#ff9764"
              strokeWidth=".7"
            />
          ))}
          {!empty &&
            purge.map(([x1, y1, x2, y2, width], i) => (
              <line key={i} x1={x1} y1={y1} x2={x2} y2={y2} stroke="#f08e48" strokeWidth={width} />
            ))}
          {!empty && (
            <rect x={tx} y={ty} width={tw} height={td} rx="1" stroke="#8bd4ff" fill="#387fa9" strokeWidth=".8" />
          )}
        </g>
        {empty && (
          <g transform={'translate(' + cx + ' ' + cy + ') scale(1 -1)'} fill="#d2dde8" textAnchor="middle">
            <text fontSize="16" fontWeight="600">
              {example.name}
            </text>
            <text y="19" fontSize="10" fontFamily="var(--font-mono)">
              {area.x1 - area.x0} × {area.y1 - area.y0} {tr('мм')}
            </text>
          </g>
        )}
      </g>
      {items.map((o) => (
        <ellipse key={o.index} cx={o.x + 1} cy={o.y + 1} rx="21" ry="11" fill={url('shade')} />
      ))}
      <g className="demo-goats">
        {items.map((o) => (
          <g key={o.index} transform={'translate(' + o.x + ' ' + o.y + ')'}>
            <use href={'#' + id + o.a} className="demo-drop" style={{ animationDelay: o.index * 6 + 'ms' }} />
          </g>
        ))}
      </g>
    </g>
  );
}

export default function PlateDemo() {
  const [index, setIndex] = useState(0);
  const example = plates[index];
  const [angle, setAngle] = useState(25);
  const [mode, setMode] = useState<Mode>('packed');
  const drag = useRef<{ x: number; angle: number } | null>(null);
  const warmed = useRef(false);
  const warm = () => {
    if (warmed.current) return;
    warmed.current = true;
    for (let i = 0; i < 36; i++) {
      const img = new Image();
      img.fetchPriority = 'low';
      img.src = face(i * 10);
    }
  };
  const step = (amount: number) => {
    warm();
    setAngle((a) => a + amount);
  };
  const select = (next: Mode) => {
    if (next === mode) return;
    if (next === 'single') setAngle(5);
    else if (mode === 'single') setAngle(25);
    setMode(next);
  };
  const count = example.copies.length;
  const copiesLabel = `${count} ${pluralRu(count, [tr('копия'), tr('копии'), tr('копий')])}`;
  const label =
    mode === 'packed'
      ? tr('Раскладка на {0}: {1} шт. Поворот стрелками влево и вправо.', example.name, count)
      : mode === 'empty'
        ? tr('Стол без моделей: {0}. Поворот стрелками влево и вправо.', example.name)
        : tr('Одна деталь крупным планом. Поворот стрелками влево и вправо.');
  return (
    <figure className="plate-demo">
      <figcaption className="demo-head">
        <div className="demo-printers" role="group" aria-label={tr('Принтер')}>
          {plates.map(({ id, name, bed }, i) => (
            <button
              type="button"
              aria-pressed={index === i}
              key={id}
              onClick={() => {
                setIndex(i);
                if (mode === 'single') select('packed');
              }}
            >
              {name}
              <small>
                {bed.area.x1 - bed.area.x0} × {bed.area.y1 - bed.area.y0} {tr('мм')}
              </small>
            </button>
          ))}
        </div>
      </figcaption>
      {example.id === 'snapmaker_u1' && mode === 'packed' && (
        <div className="demo-compare" aria-live="polite">
          <span>{tr('Вручную: 44 → Goat Packer: 52 (+18%)*')}</span>
        </div>
      )}
      <svg
        className="showcase"
        viewBox="0 0 414 288"
        role="img"
        tabIndex={0}
        aria-label={label}
        onKeyDown={(e) => {
          if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
            e.preventDefault();
            step(e.key === 'ArrowLeft' ? -10 : 10);
          }
        }}
        onPointerDown={(e) => {
          if (e.button !== 0 || !e.isPrimary) return;
          warm();
          drag.current = { x: e.clientX, angle };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (drag.current && e.isPrimary) setAngle(drag.current.angle + (e.clientX - drag.current.x) * 0.5);
        }}
        onLostPointerCapture={() => {
          drag.current = null;
        }}
      >
        {mode !== 'single' ? (
          <Plate key={example.id} angle={angle} example={example} empty={mode === 'empty'} />
        ) : (
          <g className="demo-close">
            <ellipse cx="207" cy="251" rx="82" ry="12" fill="#0b121a" opacity=".27" style={{ filter: 'blur(8px)' }} />
            <image className="demo-goats" href={face(angle)} x="44" y="-22" width="326" height="326" />
          </g>
        )}
      </svg>
      <div className="demo-foot">
        <div className="demo-switch" role="group" aria-label={tr('Пример раскладки')}>
          <button type="button" aria-pressed={mode === 'empty'} onClick={() => select('empty')}>
            {tr('Только стол')}
          </button>
          <button type="button" aria-pressed={mode === 'single'} onClick={() => select('single')}>
            {tr('1 деталь')}
          </button>
          <button type="button" aria-pressed={mode === 'packed'} onClick={() => select('packed')}>
            {copiesLabel}
          </button>
        </div>
        <button type="button" className="demo-turn" onClick={() => step(30)} aria-label={tr('Повернуть стол')}>
          <Icon name="refresh" />
          <span>{tr('Повернуть')}</span>
        </button>
      </div>
      <div className="demo-legend">
        <span>
          <i className="demo-swatch demo-swatch-tower" />
          {tr('башня очистки')}
        </span>
        <span>
          <i className="demo-swatch demo-swatch-purge" />
          {tr('линия прочистки')}
        </span>
        <span>
          <i className="demo-swatch demo-swatch-keepout" />
          {tr('зона исключения')}
        </span>
      </div>
    </figure>
  );
}

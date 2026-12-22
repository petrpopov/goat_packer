import { useId, useRef, useState } from 'react';
import { tr } from '@/i18n';
import { bedSpec } from '@/scene/bed';
import Icon from '@/components/Icon';
import { printer, copies, tower } from './u1';

// Orthographic turntable. The U1 outline, usable area, tower and placements are in mm.
// Rendered views keep the private production 3MF out of the web bundle.
const TAU = Math.PI * 2;
const elevation = (33 * TAU) / 360;
const tilt = Math.sin(elevation);
const height = Math.cos(elevation);
const bed = bedSpec(printer);
const [cx, cy] = [(bed.area.x0 + bed.area.x1) / 2, (bed.area.y0 + bed.area.y1) / 2];
const plate = bed.plate.map(([x, y]) => [x - cx, y - cy].join(',')).join(' ');
const [tx, ty, tw, td] = tower;
const face = (angle: number) => '/showcase/' + (((Math.round(angle / 10) % 36) + 36) % 36) + '.webp';

function Plate({ angle }: { angle: number }) {
  const id = useId();
  const url = (suffix: string) => 'url(#' + id + suffix + ')';
  const c = Math.cos((angle * TAU) / 360),
    s = Math.sin((angle * TAU) / 360);
  const items = copies
    .map(([x, y, a], index) => ({
      x: (x - cx) * c - (y - cy) * s,
      y: -((x - cx) * s + (y - cy) * c) * tilt,
      a,
      index,
    }))
    .sort((a, b) => a.y - b.y);
  const matrix = 'scale(1 ' + -tilt + ') rotate(' + angle + ')';
  return (
    <g transform="translate(207 157)">
      <defs>
        <linearGradient id={id + 'plate'} x1="0" x2="1" y1="0" y2="1">
          <stop stopColor="#111821" />
          <stop offset=".55" stopColor="#344352" />
          <stop offset="1" stopColor="#19232d" />
        </linearGradient>
        <linearGradient id={id + 'edge'}>
          <stop stopColor="#818a90" />
          <stop offset=".22" stopColor="#414956" />
          <stop offset=".7" stopColor="#131921" />
          <stop offset="1" stopColor="#606c74" />
        </linearGradient>
        <radialGradient id={id + 'shade'}>
          <stop stopColor="#020710" stopOpacity=".95" />
          <stop offset=".68" stopColor="#020710" stopOpacity=".6" />
          <stop offset="1" stopColor="#020710" stopOpacity="0" />
        </radialGradient>
        <pattern id={id + 'grid'} width="15" height="15" patternUnits="userSpaceOnUse">
          <path d="M0 15V0H15" fill="none" stroke="#bdd5e7" strokeWidth=".46" opacity=".53" />
        </pattern>
        <filter id={id + 'blur'} x="-50%" y="-50%" width="200%" height="200%">
          <feGaussianBlur stdDeviation="9" />
        </filter>
        {[5, 185].map((a) => (
          <image key={a} id={id + a} href={face(angle + a)} x="-30" y={-30 - 22 * height} width="60" height="60" />
        ))}
      </defs>
      <g transform="translate(0 13)" filter={url('blur')} opacity=".34">
        <polygon points={plate} transform={matrix} fill="#030810" />
      </g>
      <g transform="translate(0 5)">
        <polygon points={plate} transform={matrix} fill={url('edge')} stroke="#0c1218" strokeWidth=".7" />
      </g>
      <g transform={matrix}>
        <polygon points={plate} fill={url('plate')} stroke="#8895a4" strokeWidth="1.2" />
        <rect
          x={bed.usable.x0 - cx}
          y={bed.usable.y0 - cy}
          width={bed.usable.x1 - bed.usable.x0}
          height={bed.usable.y1 - bed.usable.y0}
          fill={url('grid')}
          stroke="#a3afbf"
          strokeWidth=".7"
        />
        <path
          d="M-131 -113v-18h18M113 -131h18v18M-131 113v18h18M113 131h18v-18"
          fill="none"
          stroke="#ff8b38"
          strokeWidth="1.7"
        />
        <g transform="scale(1 -1)" fill="#eff3fa">
          <text x="-124" y="142" fontSize="7.5" fontWeight="600" letterSpacing=".12">
            Snapmaker U1
          </text>
          <text x="123" y="142" fontSize="6" textAnchor="end" fontFamily="var(--font-mono)">
            270 × 270 mm
          </text>
          <path d="M-39 140H39" stroke="#f48539" strokeWidth="1.25" />
        </g>
        <rect x={tx - cx} y={ty - cy} width={tw} height={td} rx="1" stroke="#8bd4ff" fill="#387fa9" strokeWidth=".8" />
      </g>
      {items.map((o) => (
        <ellipse key={o.index} cx={o.x + 1} cy={o.y + 1} rx="22" ry="12" fill={url('shade')} />
      ))}
      {items.map((o) => (
        <g key={o.index} transform={'translate(' + o.x + ' ' + o.y + ')'}>
          <use href={'#' + id + o.a} className="demo-drop" style={{ animationDelay: o.index * 10 + 'ms' }} />
        </g>
      ))}
    </g>
  );
}

export default function PlateDemo() {
  const [angle, setAngle] = useState(25);
  const [packed, setPacked] = useState(true);
  const drag = useRef<{ x: number; angle: number } | null>(null);
  // The initial view requests only two images. Warm the other angles on interaction.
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
  const select = (full: boolean) => {
    if (full === packed) return;
    setAngle(full ? 25 : 5);
    setPacked(full);
  };
  return (
    <figure className="plate-demo">
      <figcaption className="demo-head">
        <span>{printer.name}</span>
        <span>{packed ? printer.bedWidthMm + ' × ' + printer.bedDepthMm + ' ' + tr('мм') : tr('Крупный план')}</span>
      </figcaption>
      <svg
        className="showcase"
        viewBox="0 0 414 288"
        role="img"
        tabIndex={0}
        aria-label={
          packed
            ? tr('Раскладка из 52 козочек на Snapmaker U1. Поворот стрелками влево и вправо.')
            : tr('Одна козочка крупным планом. Поворот стрелками влево и вправо.')
        }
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
        {packed ? (
          <Plate angle={angle} />
        ) : (
          <g className="demo-close">
            <ellipse cx="207" cy="251" rx="82" ry="12" fill="#0b121a" opacity=".27" style={{ filter: 'blur(8px)' }} />
            <image href={face(angle)} x="44" y="-22" width="326" height="326" />
          </g>
        )}
      </svg>
      <div className="demo-foot">
        <div className="demo-switch" role="group" aria-label={tr('Пример раскладки')}>
          <button type="button" aria-pressed={!packed} onClick={() => select(false)}>
            {tr('1 деталь')}
          </button>
          <button type="button" aria-pressed={packed} onClick={() => select(true)}>
            {tr('{0} копии', copies.length)}
          </button>
        </div>
        <button type="button" className="demo-turn" onClick={() => step(30)} aria-label={tr('Повернуть стол')}>
          <Icon name="refresh" />
          {tr('Повернуть')}
        </button>
      </div>
    </figure>
  );
}

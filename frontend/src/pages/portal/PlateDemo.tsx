import { useId, useRef, useState } from 'react';
import { tr } from '@/i18n';
import Icon from '@/components/Icon';
import { plates, type PlateExample } from './plates';

const elevation = (33 * Math.PI) / 180;
const tilt = Math.sin(elevation);
const height = Math.cos(elevation);
const initialAngle = 25;
const [packed, auto] = plates;
const face = (angle: number, supports: boolean) => {
  const view = ((Math.round(angle / 10) % 36) + 36) % 36;
  return `/showcase/${supports ? 'supports/' : ''}${view}.webp`;
};

// Both sets are centered on the same point. The extra 2 mm on each side fit the support brim.
function Goat({ angle, supports, id, y = 0 }: { angle: number; supports: boolean; id?: string; y?: number }) {
  const size = supports ? 64 : 60;
  return <image id={id} href={face(angle, supports)} x={-size / 2} y={y - size / 2} width={size} height={size} />;
}

// All dimensions remain in printer coordinates until the last transform. In particular,
// the printable rectangle is not the perimeter of the removable sheet.
export function Plate({
  angle,
  example,
  supports = false,
}: {
  angle: number;
  example: PlateExample;
  supports?: boolean;
}) {
  const id = useId();
  const url = (suffix: string) => 'url(#' + id + suffix + ')';
  const { bed, cx, cy, scale, copies, tower, purge, rotations } = example;
  const { usable } = bed;
  const outline = bed.plate.map(([x, y]) => x + ',' + y).join(' ');
  const [tx, ty, tw, td] = tower;
  const c = Math.cos((angle * Math.PI) / 180),
    s = Math.sin((angle * Math.PI) / 180);
  const items = copies
    .map(([x, y, a], index) => ({
      x: (x - cx) * c - (y - cy) * s,
      y: -((x - cx) * s + (y - cy) * c) * tilt,
      a,
      index,
    }))
    .sort((a, b) => a.y - b.y);
  const matrix = 'scale(1 ' + -tilt + ') rotate(' + angle + ') translate(' + -cx + ' ' + -cy + ')';
  return (
    <g transform={'translate(207 157) scale(' + scale + ')'}>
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
        {rotations.map((a) => (
          <Goat key={a} id={id + a} angle={angle + a} y={-22 * height} supports={supports} />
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
          {purge.map(([x1, y1, x2, y2, width], i) => (
            <line key={i} x1={x1} y1={y1} x2={x2} y2={y2} stroke="#f08e48" strokeWidth={width} />
          ))}
          <rect x={tx} y={ty} width={tw} height={td} rx="1" stroke="#8bd4ff" fill="#387fa9" strokeWidth=".8" />
        </g>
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

export default function PlateDemo({ workspace = false }: { workspace?: boolean }) {
  const [example, setExample] = useState(packed);
  const [angle, setAngle] = useState(initialAngle);
  const [supports, setSupports] = useState(workspace);
  const [closeUp, setCloseUp] = useState(false);
  // Browsers can match :focus-visible on a programmatically focused SVG even after a click.
  const [pointerFocus, setPointerFocus] = useState(false);
  const scene = useRef<SVGSVGElement>(null);
  const drag = useRef<{ x: number; angle: number } | null>(null);
  const warmed = useRef(new Set<boolean>());
  const warm = () => {
    if (warmed.current.has(supports)) return;
    warmed.current.add(supports);
    for (let i = 0; i < 36; i++) {
      const img = new Image();
      img.fetchPriority = 'low';
      img.src = face(i * 10, supports);
    }
  };
  const label = closeUp
    ? tr('Одна фигурка. Поворот стрелками влево и вправо.')
    : tr('Раскладка на {0}: {1} шт. Поворот стрелками влево и вправо.', example.name, example.copies.length);
  return (
    <figure className={workspace ? 'plate-demo demo-workspace' : 'plate-demo'}>
      <figcaption className="demo-head">
        <div className="demo-layouts" role="group" aria-label={tr('Сравнить раскладки')}>
          {[auto, packed].map((layout) => (
            <button
              type="button"
              key={layout.id}
              aria-pressed={example === layout}
              onClick={() => {
                setExample(layout);
                setCloseUp(false);
              }}
            >
              <strong>{layout.copies.length}</strong>
              <span>
                {layout === auto ? 'OrcaSlicer' : 'Goat Packer'}
                <small>
                  {layout === auto ? 'Auto Arrange' : tr('На {0} больше', packed.copies.length - auto.copies.length)}
                </small>
              </span>
            </button>
          ))}
        </div>
      </figcaption>
      {workspace && (
        <div className="demo-controls">
          <label className="check">
            <input type="checkbox" checked={supports} onChange={(e) => setSupports(e.target.checked)} />
            {tr('Показывать поддержки')}
          </label>
          <button type="button" className="btn" onClick={() => setCloseUp(!closeUp)}>
            <Icon name={closeUp ? 'plate' : 'cube'} />
            {closeUp ? tr('Весь стол') : tr('Одна фигурка')}
          </button>
        </div>
      )}
      <div className="demo-scene">
        <svg
          ref={scene}
          className="showcase"
          data-pointer-focus={pointerFocus || undefined}
          viewBox="0 0 414 288"
          role="img"
          tabIndex={0}
          aria-label={label}
          onBlur={() => setPointerFocus(false)}
          onKeyDown={(e) => {
            setPointerFocus(false);
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
              e.preventDefault();
              warm();
              setAngle((a) => a + (e.key === 'ArrowLeft' ? -10 : 10));
            } else if (e.key === 'Home') {
              e.preventDefault();
              setAngle(initialAngle);
            }
          }}
          onPointerDown={(e) => {
            if (e.button !== 0 || !e.isPrimary) return;
            e.preventDefault();
            setPointerFocus(true);
            e.currentTarget.focus({ preventScroll: true });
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
          {closeUp ? (
            <g className="demo-close">
              <g transform="translate(207 144) scale(4.5)">
                <Goat angle={angle} supports={supports} />
              </g>
            </g>
          ) : (
            <Plate key={example.id} angle={angle} example={example} supports={supports} />
          )}
        </svg>
        {(angle - initialAngle) % 360 !== 0 && (
          <button
            type="button"
            className="icon-btn bordered scene-reset"
            aria-label={tr('Сбросить вид')}
            data-tip={tr('Сбросить вид')}
            data-tip-pos="right"
            onClick={(event) => {
              setAngle(initialAngle);
              setPointerFocus(event.detail !== 0);
              scene.current?.focus({ preventScroll: true });
            }}
          >
            <Icon name="focus" />
          </button>
        )}
      </div>
      <div className="demo-foot">
        <strong>{example.name}</strong>
        <span>{tr('Перетащите, чтобы повернуть')}</span>
      </div>
      {workspace && (
        <p className="demo-note">
          {tr('У OrcaSlicer показан первый из трёх столов (19 + 19 + 14). Настройки зазора различались.')}
          {supports && <> {tr('Поддержки показаны на примере одной фигурки.')}</>}
        </p>
      )}
    </figure>
  );
}

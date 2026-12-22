import { tr } from '@/i18n';
import { memo, useRef, useState } from 'react';
import Icon from '@/components/Icon';

// A small orthographic renderer for our original sample, not the packer or a user file.
// Project the toothed flange, hub and through-hole from the same 3D rings at every angle.
type Pt = [number, number];
type Project = (x: number, y: number, z?: number) => string;
const TAU = Math.PI * 2;
const ring = (count: number, radius: (i: number) => number): Pt[] =>
  Array.from({ length: count }, (_, i) => {
    const a = (i * TAU) / count;
    return [Math.cos(a) * radius(i), Math.sin(a) * radius(i)];
  });
const teeth = ring(60, (i) => [20, 23, 23, 20, 20][i % 5]);
const hub = ring(48, () => 14.5),
  bore = ring(48, () => 7.5);
const board: Pt[] = [
  [-86, -72],
  [86, -72],
  [91, -67],
  [91, 66],
  [85, 72],
  [-85, 72],
  [-91, 66],
  [-91, -67],
];
const placements: Pt[] = [-32, 32].flatMap((y) => [-54, 0, 54].map((x) => [x, y] as Pt));
function outline(loop: Pt[], z: number, project: Project) {
  return 'M' + loop.map(([x, y]) => project(x, y, z)).join('L') + 'Z';
}
function Walls({
  loop,
  bottom,
  top,
  project,
  yaw,
  inward = false,
}: {
  loop: Pt[];
  bottom: number;
  top: number;
  project: Project;
  yaw: number;
  inward?: boolean;
}) {
  return loop.map(([x, y], i) => {
    const [u, v] = loop[(i + 1) % loop.length];
    const dx = u - x,
      dy = v - y,
      length = Math.hypot(dx, dy),
      sign = inward ? -1 : 1;
    const nx = (sign * dy) / length,
      ny = (-sign * dx) / length;
    const depth = nx * Math.sin(yaw) + ny * Math.cos(yaw);
    if (depth < 0) return null;
    const light = 39 + Math.round(35 * (-nx * Math.cos(yaw) + ny * Math.sin(yaw))) + (inward ? -16 : 12);
    const fill = `color-mix(in srgb, var(--part-face) ${Math.max(14, light)}%, #372e29)`;
    return (
      <path
        key={i}
        d={`M${project(x, y, bottom)}L${project(u, v, bottom)}L${project(u, v, top)}L${project(x, y, top)}Z`}
        fill={fill}
        stroke={fill}
        strokeWidth="0.45"
      />
    );
  });
}
function Flange({ project, yaw }: { project: Project; yaw: number }) {
  return (
    <>
      <path d={outline(teeth, 0, project)} fill="var(--demo-shadow)" transform="translate(1 3)" />
      <Walls loop={bore} bottom={0} top={17} project={project} yaw={yaw} inward />
      <Walls loop={teeth} bottom={0.5} top={7} project={project} yaw={yaw} />
      <path d={outline(teeth, 7, project) + outline(bore, 7, project)} fillRule="evenodd" fill="var(--part-face)" />
      <path d={outline(teeth, 7, project)} fill="none" stroke="var(--part-edge)" strokeWidth="0.8" />
      <Walls loop={hub} bottom={7} top={17} project={project} yaw={yaw} />
      <path
        d={outline(hub, 17, project) + outline(bore, 17, project)}
        fillRule="evenodd"
        fill="var(--part-face)"
        stroke="var(--part-edge)"
        strokeWidth="0.8"
      />
    </>
  );
}
const Drawing = memo(function Drawing({ angle, many }: { angle: number; many: boolean }) {
  const yaw = (angle * Math.PI) / 180,
    c = Math.cos(yaw),
    s = Math.sin(yaw);
  const project: Project = (x, y, z = 0) =>
    `${(270 + (x * c - y * s) * 2.15).toFixed(2)},${(169 + (x * s + y * c) * 1.12 - z * 1.83).toFixed(2)}`;
  const sorted = (many ? placements : [[0, 0] as Pt])
    .map(([x, y], i) => ({ x, y, i, depth: x * s + y * c }))
    .sort((a, b) => a.depth - b.depth);
  const grid = [];
  for (let x = -80; x <= 80; x += 10) grid.push(`M${project(x, -71)}L${project(x, 71)}`);
  for (let y = -60; y <= 60; y += 10) grid.push(`M${project(-90, y)}L${project(90, y)}`);
  return (
    <>
      <path d={outline(board, -6, project)} transform="translate(0 5)" fill="var(--demo-shadow)" />
      <path d={outline(board, -5, project)} fill="var(--demo-base)" stroke="var(--demo-rim)" strokeWidth="1.2" />
      <path d={outline(board, 0, project)} fill="var(--demo-bed)" stroke="var(--demo-rim)" strokeWidth="1.5" />
      <path d={grid.join('')} fill="none" stroke="var(--demo-grid)" strokeWidth="0.65" />
      {[-82, 82].flatMap((x) =>
        [-63, 63].map((y) => (
          <path
            key={`${x},${y}`}
            d={outline(
              ring(16, () => 1.35),
              0,
              (u, v) => project(x + u, y + v)
            )}
            fill="var(--demo-rim)"
          />
        ))
      )}
      {sorted.map(({ x, y, i }) => (
        <g key={i} className={i === 0 || !many ? 'sample-master' : 'sample-copy'}>
          <Flange project={(u, v, z) => project(u + x, v + y, z)} yaw={yaw} />
        </g>
      ))}
    </>
  );
});

export default function PlateDemo() {
  const [angle, setAngle] = useState(-28);
  const [many, setMany] = useState(true);
  const drag = useRef<{ x: number; angle: number } | null>(null);
  return (
    <figure className="plate-demo">
      <figcaption className="demo-head">
        <span>
          <i />
          {tr('Образец раскладки')}
        </span>
        <span className="mono">3D / 01</span>
      </figcaption>
      <div className="demo-paper">
        <svg
          viewBox="0 0 540 325"
          role="img"
          tabIndex={0}
          aria-label={tr('Учебный стол: {0}. Для поворота используйте стрелки влево и вправо.', many ? tr('шесть втулок') : tr('одна втулка'))}
          onKeyDown={(e) => {
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
              e.preventDefault();
              setAngle((a) => a + (e.key === 'ArrowLeft' ? -10 : 10));
            }
          }}
          onPointerDown={(e) => {
            if (e.button !== 0) return;
            drag.current = { x: e.clientX, angle };
            e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerMove={(e) => {
            if (drag.current) setAngle(drag.current.angle + (e.clientX - drag.current.x) * 0.45);
          }}
          onLostPointerCapture={() => {
            drag.current = null;
          }}
        >
          <Drawing angle={angle} many={many} />
        </svg>
        <span className="demo-axis mono" aria-hidden="true">
          X / Y / Z
        </span>
        <button
          className="demo-turn"
          type="button"
          title={tr('Повернуть стол')}
          aria-label={tr('Повернуть стол')}
          onClick={() => setAngle((a) => a + 30)}
        >
          <Icon name="refresh" />
        </button>
      </div>
      <div className="demo-foot">
        <span>{tr('Зубчатая втулка')}</span>
        <div className="demo-switch" role="group" aria-label={tr('Пример раскладки')}>
          <button type="button" aria-pressed={!many} onClick={() => setMany(false)}>
            {tr('1 деталь')}
          </button>
          <button type="button" aria-pressed={many} onClick={() => setMany(true)}>
            {tr('6 копий')}
          </button>
        </div>
      </div>
    </figure>
  );
}

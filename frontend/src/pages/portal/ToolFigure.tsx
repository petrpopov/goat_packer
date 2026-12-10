import { useId } from 'react';

/** Два листа одного чертежа: вид деталей сверху и шкала партий. */
export default function ToolFigure({ kind }: { kind: 'pack' | 'schedule' }) {
  const id = useId();
  if (kind === 'schedule')
    return (
      <svg className="tool-figure time-figure" viewBox="0 0 320 144" aria-hidden="true">
        <path d="M18 29H302 M18 61H302 M18 94H302 M18 125H302" fill="none" stroke="var(--border)" />
        {[24, 92, 160, 228, 296].map((x, i) => (
          <g key={x}>
            <path d={`M${x} 26V125`} stroke="var(--border-strong)" strokeDasharray="2 5" />
            <text x={x} y="19" textAnchor="middle">
              {['08', '12', '16', '20', '00'][i]}
            </text>
          </g>
        ))}
        {[
          [24, 35, 77],
          [106, 68, 93],
          [205, 101, 91],
        ].map(([x, y, w], i) => (
          <g key={x}>
            <rect x={x} y={y} width={w} height="20" rx="2" fill="var(--time-soft)" stroke="var(--time-ink)" />
            <text x={x + 8} y={y + 14} className="time-mark">
              0{i + 1}
            </text>
          </g>
        ))}
      </svg>
    );
  const body = 'M-16-18H11Q17-18 17-11V-5Q17 0 11 0H2V11Q2 17-5 17H-16Q-20 17-20 12V-13Q-20-18-16-18Z';
  return (
    <svg className="tool-figure nest-figure" viewBox="0 0 320 144" aria-hidden="true">
      <defs>
        <pattern id={id} width="12" height="12" patternUnits="userSpaceOnUse">
          <path d="M0 12V0H12" fill="none" stroke="var(--border-strong)" strokeWidth=".4" />
        </pattern>
      </defs>
      <rect x="22" y="14" width="274" height="116" fill={`url(#${id})`} stroke="var(--accent-2)" />
      {Array.from({ length: 10 }, (_, i) => (
        <g
          key={i}
          transform={`translate(${48 + (i % 5) * 52 + (i > 4 ? 9 : 0)} ${i > 4 ? 96 : 50}) rotate(${i % 2 ? 180 : 0})`}
        >
          <path d={body} fill="var(--accent-2-soft)" stroke="var(--accent-2)" strokeWidth="1.4" />
          <circle cx="-9" cy="-8" r="3" stroke="var(--accent-2)" fill="none" />
        </g>
      ))}
      <path d="M18 14h8m-4-4v8m270 112h8m-4-4v8" stroke="var(--accent-2)" />
    </svg>
  );
}

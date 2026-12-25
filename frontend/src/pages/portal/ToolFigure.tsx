import { useId } from 'react';
import { tr } from '@/i18n';

export default function ToolFigure({ kind }: { kind: 'pack' | 'schedule' | 'cli' }) {
  const id = useId();
  if (kind === 'pack') {
    return (
      <svg className="tool-figure" viewBox="0 0 360 172" aria-hidden="true">
        <defs>
          <pattern id={id + 'grid'} width="16" height="16" patternUnits="userSpaceOnUse">
            <path d="M0 16V0H16" stroke="#a8c9dd" opacity=".25" fill="none" />
          </pattern>
        </defs>
        {/* Left: loose Auto Arrange bounding-box grid */}
        <g transform="translate(16 14)">
          <rect width="144" height="144" rx="8" fill="#18232d" stroke="#5b6d7f" />
          <rect x="8" y="8" width="128" height="128" rx="4" fill={`url(#${id}grid)`} />
          <text x="12" y="23" fontSize="10" fontFamily="var(--font-mono)" fill="#9fb0bf">
            Auto Arrange
          </text>
          {[0, 1].map((row) =>
            [0, 1].map((col) => (
              <g key={`${row}-${col}`} transform={`translate(${18 + col * 58} ${34 + row * 52})`}>
                <rect width="46" height="42" fill="none" stroke="#879aaa" strokeDasharray="3 3" opacity=".6" />
                <path
                  d="M6 4h10q4 0 4 4v22h18q4 0 4 4v4q0 4-4 4H6q-4 0-4-4V8q0-4 4-4Z"
                  fill="#314150"
                  stroke="#7f93a6"
                  strokeWidth="1.4"
                />
              </g>
            ))
          )}
        </g>
        {/* Arrow */}
        <path d="M168 86h22m-6-6 6 6-6 6" fill="none" stroke="var(--accent-fill)" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
        {/* Right: tight rotated contour nesting */}
        <g transform="translate(198 14)">
          <rect width="146" height="144" rx="8" fill="#18232d" stroke="var(--accent-fill)" strokeWidth="1.4" />
          <rect x="8" y="8" width="130" height="128" rx="4" fill={`url(#${id}grid)`} />
          <text x="12" y="23" fontSize="10" fontFamily="var(--font-mono)" fill="#5cd8c2" fontWeight="600">
            Goat Packer
          </text>
          {[0, 1].map((row) =>
            [0, 1].map((col) => (
              <g key={`${row}-${col}`} transform={`translate(${16 + col * 58} ${34 + row * 50})`}>
                <path
                  d="M4 4h10q4 0 4 4v22h18q4 0 4 4v4q0 4-4 4H4q-4 0-4-4V8q0-4 4-4Z"
                  fill="var(--accent-soft)"
                  stroke="var(--accent-fill)"
                  strokeWidth="1.5"
                />
                <path
                  d="M4 4h10q4 0 4 4v22h18q4 0 4 4v4q0 4-4 4H4q-4 0-4-4V8q0-4 4-4Z"
                  fill="var(--accent-2-soft)"
                  stroke="var(--accent-2)"
                  strokeWidth="1.5"
                  transform="translate(52 38) rotate(180)"
                />
              </g>
            ))
          )}
        </g>
      </svg>
    );
  }
  if (kind === 'cli') {
    return (
      <svg className="tool-figure" viewBox="0 0 360 172" aria-hidden="true">
        <rect x="14" y="14" width="332" height="144" rx="10" fill="#14191f" stroke="#475564" />
        <circle cx="32" cy="30" r="4" fill="#ff6b6b" opacity=".8" />
        <circle cx="46" cy="30" r="4" fill="#ffd166" opacity=".8" />
        <circle cx="60" cy="30" r="4" fill="#5cd8c2" opacity=".8" />
        <path d="M14 44h332" stroke="#2c3642" strokeWidth="1" />
        <text x="28" y="68" fontSize="11.5" fontFamily="var(--font-mono)" fill="#ff963f">
          $ colored_3mf_packer
        </text>
        <text x="44" y="88" fontSize="11" fontFamily="var(--font-mono)" fill="#c7d5e2">
          --source part.3mf --orientation auto
        </text>
        <text x="44" y="106" fontSize="11" fontFamily="var(--font-mono)" fill="#9fb0bf">
          --profile printer.json --output out.3mf
        </text>
        <text x="28" y="134" fontSize="11.5" fontFamily="var(--font-mono)" fill="#5cd8c2" fontWeight="600">
          ✓ packed.3mf ready
        </text>
      </svg>
    );
  }
  return (
    <svg className="tool-figure" viewBox="0 0 360 172" aria-hidden="true">
      <rect x="14" y="14" width="332" height="144" rx="10" fill="#18232d" stroke="#5b6d7f" />
      {/* 24h timeline axis */}
      <path d="M32 122h296" stroke="#788ea3" strokeWidth="1.5" />
      {[
        { x: 40, label: '08:00' },
        { x: 136, label: '14:00' },
        { x: 232, label: '22:00' },
        { x: 316, label: '08:00' },
      ].map(({ x, label }) => (
        <g key={x + label}>
          <path d={`M${x} 116v12`} stroke="#9fb0bf" strokeWidth="1.5" />
          <text x={x} y="142" textAnchor="middle" fontSize="11" fontFamily="var(--font-mono)" fill="#c7d5e2">
            {label}
          </text>
        </g>
      ))}
      {/* Daytime batches */}
      <g>
        <rect x="40" y="54" width="88" height="40" rx="5" fill="var(--accent-soft)" stroke="var(--accent-fill)" strokeWidth="1.6" />
        <text x="50" y="79" fontSize="11" fontFamily="var(--font-mono)" fill="#f5f4f1">
          {tr('День · 1')}
        </text>
      </g>
      <g>
        <rect x="136" y="54" width="88" height="40" rx="5" fill="var(--accent-soft)" stroke="var(--accent-fill)" strokeWidth="1.6" />
        <text x="146" y="79" fontSize="11" fontFamily="var(--font-mono)" fill="#f5f4f1">
          {tr('День · 2')}
        </text>
      </g>
      {/* Overnight batch */}
      <g>
        <rect x="232" y="54" width="84" height="40" rx="5" fill="var(--accent-2-soft)" stroke="var(--accent-2)" strokeWidth="1.6" />
        <text x="242" y="79" fontSize="11" fontFamily="var(--font-mono)" fill="#f5f4f1">
          {tr('Ночь')}
        </text>
      </g>
      <text x="32" y="34" fontSize="10.5" fontFamily="var(--font-mono)" fill="#9fb0bf">
        {tr('Смена столов: 08:00–22:00 · Ночью без остановок')}
      </text>
    </svg>
  );
}

import { useId } from 'react';
import { Plate } from './PlateDemo';
import { plates } from './plates';

// Small illustrations share the same perspective and lighting as the full plate.
export default function ToolFigure({ kind }: { kind: 'pack' | 'schedule' }) {
  const id = useId();
  if (kind === 'pack')
    return (
      <svg className="tool-figure" viewBox="0 0 414 288" aria-hidden="true">
        <Plate angle={25} example={plates[0]} />
      </svg>
    );
  return (
    <svg className="tool-figure" viewBox="0 0 360 172" aria-hidden="true">
      <defs>
        <linearGradient id={id + 'body'} x2=".8" y2="1">
          <stop stopColor="#1c4048" />
          <stop offset="1" stopColor="#18232d" />
        </linearGradient>
        <linearGradient id={id + 'rim'}>
          <stop stopColor="#6c7d91" />
          <stop offset=".62" stopColor="#233341" />
          <stop offset="1" stopColor="#728193" />
        </linearGradient>
        <pattern id={id + 'mesh'} width="19" height="19" patternUnits="userSpaceOnUse">
          <path d="M0 19V0H19" stroke="#a8c9dd" opacity=".32" fill="none" />
        </pattern>
      </defs>
      <g transform="translate(179 95) rotate(-13) skewX(26) scale(1 .72)">
        <rect
          x="-112"
          y="-62"
          width="224"
          height="142"
          rx="10"
          fill="#060d15"
          opacity=".28"
          style={{ filter: 'blur(8px)' }}
        />
        <rect x="-117" y="-64" width="234" height="140" rx="8" fill={'url(#' + id + 'rim)'} />
        <rect x="-112" y="-70" width="228" height="140" rx="8" fill={'url(#' + id + 'body)'} stroke="#788595" />
        <rect
          x="-104"
          y="-62"
          width="212"
          height="124"
          rx="4"
          fill={'url(#' + id + 'mesh)'}
          stroke="#90abba"
          strokeWidth=".7"
        />
        <path d="M-94-31H98M-94 1H98M-94 33H98" stroke="#a6cfd1" strokeOpacity=".4" strokeDasharray="3 4" />
        {[
          [-90, -50, 89, '#ff9947'],
          [-21, -18, 111, '#5cd8c2'],
          [-84, 14, 61, '#75b6ff'],
          [-10, 14, 75, '#ffc177'],
        ].map(([x, y, w, color], i) => (
          <g key={i} transform={'translate(' + x + ' ' + y + ')'}>
            <rect width={w} y="6" height="21" rx="4" fill="#071318" />
            <rect width={w} height="21" rx="4" fill={String(color)} />
            <path d="M7 6H21" stroke="#fff" opacity=".7" strokeLinecap="round" strokeWidth="2" />
          </g>
        ))}
      </g>
      <g transform="translate(257 104) rotate(12)">
        <circle cy="7" r="44" fill="#121d28" />
        <circle r="44" fill="#e1e9ed" stroke="#97b1bf" strokeWidth="2" />
        <circle r="38" fill="#fcf8ed" stroke="#b4c6cf" />
        {Array.from({ length: 12 }, (_, i) => (
          <path key={i} d="M0-30V-34" stroke="#4d6470" strokeWidth="2.4" transform={'rotate(' + 30 * i + ')'} />
        ))}
        <path
          d="M-17-10 0 0 13-21"
          fill="none"
          stroke="#1c2a35"
          strokeWidth="5"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        <path d="M0 0 17 20" stroke="#db5915" strokeWidth="2.5" />
        <circle r="4" fill="#eb712c" />
      </g>
    </svg>
  );
}

import { ArrowUp, Link2 } from "lucide-react";

export function VideoArt({ link = false }: { link?: boolean }) {
  return (
    <span className="file-art" aria-hidden="true">
      <svg width="124" height="94" viewBox="0 0 124 94" fill="none">
        <defs>
          <linearGradient id="sheet" x1="26" y1="5" x2="79" y2="75" gradientUnits="userSpaceOnUse">
            <stop stopColor="#cae0ff" />
            <stop offset="1" stopColor="#8facff" />
          </linearGradient>
          <linearGradient id="movie" x1="34" y1="17" x2="73" y2="79" gradientUnits="userSpaceOnUse">
            <stop stopColor="#709cff" />
            <stop offset=".53" stopColor="#4476fa" />
            <stop offset="1" stopColor="#2853e9" />
          </linearGradient>
          <linearGradient id="edge" x1="60" y1="21" x2="60" y2="42" gradientUnits="userSpaceOnUse">
            <stop stopColor="white" stopOpacity=".52" />
            <stop offset="1" stopColor="white" stopOpacity="0" />
          </linearGradient>
          <filter id="shadow" x="-50%" y="-50%" width="200%" height="200%">
            <feDropShadow dx="0" dy="6" stdDeviation="5" floodColor="#2e5dec" floodOpacity=".22" />
          </filter>
        </defs>
        <g strokeLinecap="round" strokeWidth="2.2">
          <path d="M11 46h-6m3-3v6m91-31h9m-4.5-4.5v9" stroke="#9dbbff" />
          <path d="M23 16h-6m3-3v6m90 37h6m-3-3v6" stroke="#c7d9ff" />
        </g>
        <circle cx="13" cy="65" r="1.8" fill="#91b0ff" />
        <circle cx="88" cy="7" r="2" fill="#c6d9ff" />
        <g transform="rotate(11 62 40)">
          <rect x="31" y="12" width="65" height="51" rx="10" fill="url(#sheet)" stroke="#9dbaff" />
          <path
            d="M39 19h43"
            stroke="white"
            strokeOpacity=".5"
            strokeWidth="2.6"
            strokeLinecap="round"
          />
        </g>
        <g transform="rotate(-9 57 48)" filter="url(#shadow)">
          <rect x="22" y="22" width="72" height="53" rx="11" fill="url(#movie)" />
          <rect
            x="23"
            y="23"
            width="70"
            height="51"
            rx="10"
            stroke="url(#edge)"
            strokeWidth="1.5"
          />
          {!link && (
            <path
              d="M52 39.7c0-1.7 1.8-2.7 3.3-1.9l15 8.8a2.2 2.2 0 0 1 0 3.8l-15 8.8a2.2 2.2 0 0 1-3.3-1.9z"
              fill="white"
            />
          )}
        </g>
      </svg>
      {link && <Link2 className="art-link" size={34} strokeWidth={2.4} />}
      <span className="badge-arrow">
        <ArrowUp size={19} strokeWidth={2.7} />
      </span>
    </span>
  );
}

// A display of the sample's audio envelope, separate from the evidence analysis.
export function Waveform({ active = false }: { active?: boolean }) {
  return (
    <span className={"waveform" + (active ? " moving" : "")} aria-hidden="true">
      {heights.map((height, i) => (
        <i key={i} style={{ height: height + "%", animationDelay: -(i % 13) * 0.087 + "s" }} />
      ))}
    </span>
  );
}
const heights = [
  6, 9, 10, 7, 14, 24, 39, 18, 32, 59, 38, 18, 29, 13, 8, 16, 19, 43, 67, 31, 46, 22, 9, 11, 8, 13,
  17, 10, 15, 32, 62, 76, 38, 58, 30, 14, 27, 47, 28, 19, 11, 9, 8, 11, 13, 24, 49, 34, 62, 95, 48,
  81, 40, 29, 54, 21, 32, 16, 9, 18, 28, 13, 15, 12, 20, 33, 52, 35, 25, 41, 14, 8, 15, 19, 12, 21,
  25, 52, 78, 43, 88, 56, 33, 48, 20, 14, 8, 12, 19, 42, 28, 16, 31, 18, 12, 8, 11, 17, 15, 10, 7,
  6,
];

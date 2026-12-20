// 内联 SVG 描边图标（项目规范：全项目不使用 Emoji 作图标）。
type IconProps = { size?: number; style?: React.CSSProperties; className?: string };

function Svg({ size = 15, style, className, children }: IconProps & { children: React.ReactNode }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2}
      strokeLinecap="round"
      strokeLinejoin="round"
      style={{ flexShrink: 0, verticalAlign: '-0.15em', ...style }}
      className={className}
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

export const Bolt = (p: IconProps) => (
  <Svg {...p}><path d="M13 2 4 14h7l-1 8 9-12h-7l1-8z" /></Svg>
);

export const Flame = (p: IconProps) => (
  <Svg {...p}>
    <path d="M12 22c4 0 7-2.7 7-6.6 0-2.9-1.7-4.9-3.1-6.5C14.6 7.4 13 5.7 13 2c-3.5 2.2-6 5.6-6 8.9 0 1.1.3 2 .7 2.8C6.4 12.4 5.5 10.8 5.5 9 4.5 10.6 4 12.6 4 15.4 4 19.3 8 22 12 22z" />
    <path d="M12 22c1.9 0 3.5-1.3 3.5-3.3 0-1.9-1.6-3-3.5-5.2-1.9 2.2-3.5 3.3-3.5 5.2 0 2 1.6 3.3 3.5 3.3z" />
  </Svg>
);

export const Clock = (p: IconProps) => (
  <Svg {...p}><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></Svg>
);

export const Download = (p: IconProps) => (
  <Svg {...p}><path d="M12 3v12" /><path d="m7 11 5 5 5-5" /><path d="M5 21h14" /></Svg>
);

export const Contrast = (p: IconProps) => (
  <Svg {...p}><circle cx="12" cy="12" r="9" /><path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor" /></Svg>
);

export const Droplet = (p: IconProps) => (
  <Svg {...p}><path d="M12 3s6 6.3 6 10.5a6 6 0 0 1-12 0C6 9.3 12 3 12 3z" /></Svg>
);

export const ShieldCheck = (p: IconProps) => (
  <Svg {...p}><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" /><path d="m9 12 2 2 4-4" /></Svg>
);

export const Check = (p: IconProps) => (
  <Svg {...p}><path d="m5 12 4.5 4.5L19 7" /></Svg>
);

export const X = (p: IconProps) => (
  <Svg {...p}><path d="M6 6l12 12" /><path d="M18 6 6 18" /></Svg>
);

export const Skip = (p: IconProps) => (
  <Svg {...p}><path d="m6 5 7 7-7 7" /><path d="m13 5 7 7-7 7" /></Svg>
);

export const Book = (p: IconProps) => (
  <Svg {...p}>
    <path d="M4 5a2 2 0 0 1 2-2h13v16H6a2 2 0 0 0-2 2z" />
    <path d="M4 19a2 2 0 0 1 2-2h13" />
    <path d="M9 7h6" />
  </Svg>
);

export const AlertTriangle = (p: IconProps) => (
  <Svg {...p}><path d="M12 4 2.5 20h19z" /><path d="M12 10v4" /><path d="M12 17h.01" /></Svg>
);

export const FileText = (p: IconProps) => (
  <Svg {...p}>
    <path d="M6 3h8l5 5v13H6z" />
    <path d="M14 3v5h5" />
    <path d="M9 13h7M9 17h5" />
  </Svg>
);

export const Folder = (p: IconProps) => (
  <Svg {...p}><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" /></Svg>
);

export const BookStack = (p: IconProps) => (
  <Svg {...p}>
    <path d="M4 5a2 2 0 0 1 2-2h13v16H6a2 2 0 0 0-2 2z" />
    <path d="M4 19a2 2 0 0 1 2-2h13" />
    <path d="M8 7h7M8 10.5h5" />
  </Svg>
);

export const Diamond = (p: IconProps) => (
  <Svg {...p}><path d="M12 3l8 9-8 9-8-9z" /><path d="M12 8.5 15.5 12 12 15.5 8.5 12z" /></Svg>
);

export const Copyright = (p: IconProps) => (
  <Svg {...p}><circle cx="12" cy="12" r="9" /><path d="M15 9.5a4 4 0 1 0 0 5" /></Svg>
);

export const Plus = (p: IconProps) => (
  <Svg {...p}><path d="M12 5v14" /><path d="M5 12h14" /></Svg>
);

export const ArrowRight = (p: IconProps) => (
  <Svg {...p}><path d="M5 12h14" /><path d="m13 6 6 6-6 6" /></Svg>
);

export const Search = (p: IconProps) => (
  <Svg {...p}><circle cx="11" cy="11" r="8" /><path d="M21 21l-4.35-4.35" /></Svg>
);

export const Help = (p: IconProps) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="9" />
    <path d="M9.5 9.5a2.5 2.5 0 0 1 4.8.8c0 1.7-2.3 2.2-2.3 3.7" />
    <circle cx="12" cy="17.2" r="0.6" fill="currentColor" />
  </Svg>
);

export const Settings = (p: IconProps) => (
  <Svg {...p}>
    <circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
  </Svg>
);

export const ArrowUp = (p: IconProps) => (
  <Svg {...p}><path d="M12 19V5" /><path d="m6 11 6-6 6 6" /></Svg>
);

export const ArrowDown = (p: IconProps) => (
  <Svg {...p}><path d="M12 5v14" /><path d="m6 13 6 6 6-6" /></Svg>
);

export const Pencil = (p: IconProps) => (
  <Svg {...p}><path d="M4 20h4L19 9l-4-4L4 16z" /><path d="m13.5 6.5 4 4" /></Svg>
);

export const Merge = (p: IconProps) => (
  <Svg {...p}><path d="M7 4v5l5 4 5-4V4" /><path d="M12 13v7" /><path d="m9 17 3 3 3-3" /></Svg>
);

export const Scissors = (p: IconProps) => (
  <Svg {...p}><circle cx="6" cy="6" r="2.5" /><circle cx="6" cy="18" r="2.5" /><path d="M8 8l12 10M8 16 20 6" /></Svg>
);

export function NetMarkLogo({ className = "h-7 w-7 shrink-0" }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className={className}
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="nm-bg" x1="2" y1="2" x2="30" y2="30" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#358aff" />
          <stop offset="100%" stopColor="#0f4cba" />
        </linearGradient>
        <radialGradient id="nm-glow" cx="23.8" cy="10.4" r="6.2" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#91e0ff" stopOpacity="0.42" />
          <stop offset="100%" stopColor="#91e0ff" stopOpacity="0" />
        </radialGradient>
      </defs>
      <rect x="1.5" y="1.5" width="29" height="29" rx="7.5" fill="url(#nm-bg)" />
      <rect
        x="2.2"
        y="2.2"
        width="27.6"
        height="27.6"
        rx="6.9"
        stroke="white"
        strokeOpacity="0.2"
        strokeWidth="0.7"
      />
      <circle cx="23.8" cy="10.4" r="6.2" fill="url(#nm-glow)" />
      <line
        x1="7.0"
        y1="21.6"
        x2="25.0"
        y2="21.6"
        stroke="white"
        strokeOpacity="0.24"
        strokeWidth="1.0"
        strokeLinecap="round"
      />
      <path
        d="M7.6 22.15L12.7 11.15L18.2 21.15L23.8 10.95"
        stroke="#08163a"
        strokeOpacity="0.22"
        strokeWidth="3.3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M7.6 21.6L12.7 10.6L18.2 20.6L23.8 10.4"
        stroke="white"
        strokeWidth="3.3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="23.8" cy="10.4" r="2.55" fill="#91e0ff" />
      <circle cx="23.8" cy="10.4" r="1.05" fill="#0f4cba" />
    </svg>
  );
}

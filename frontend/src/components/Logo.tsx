export function LogoMark({ className }: { className?: string }) {
  return (
    <svg
      className={className}
      viewBox="0 0 64 64"
      role="img"
      aria-label="Editors' Desk logo"
      xmlns="http://www.w3.org/2000/svg"
    >
      <rect x="4" y="4" width="56" height="56" rx="15" fill="#5e81ac" />
      <path
        d="M21 12h14l9 9v27a4 4 0 0 1-4 4H21a4 4 0 0 1-4-4V16a4 4 0 0 1 4-4Z"
        fill="#eceff4"
      />
      <path d="M35 12v5a4 4 0 0 0 4 4h5l-9-9Z" fill="#d8dee9" />
      <rect x="22" y="28" width="14" height="3" rx="1.5" fill="#5e81ac" />
      <rect x="22" y="35" width="11" height="3" rx="1.5" fill="#81a1c1" />
      <rect x="22" y="42" width="7" height="3" rx="1.5" fill="#81a1c1" />
      <path
        d="M33 53l7-18c1-2.5 4.7-3.4 7-1.8l3.8 2.7c2 1.4 2.4 4.2.9 6.1L33 53Z"
        fill="#ebcb8b"
      />
      <path
        d="M35.5 49.5 45 40"
        stroke="#2e3440"
        strokeWidth="1.8"
        strokeLinecap="round"
      />
      <circle cx="45" cy="40" r="1.6" fill="#2e3440" />
    </svg>
  )
}

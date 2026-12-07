// Simple line icons. They take the text color, and are hidden from screen readers
// because the text beside them already says what they mean.

function Icon({ children, size = 20 }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor"
      strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">
      {children}
    </svg>
  );
}

export const DashboardIcon = () => (
  <Icon><rect x="3" y="3" width="7" height="9" rx="1.5" /><rect x="14" y="3" width="7" height="5" rx="1.5" />
    <rect x="14" y="12" width="7" height="9" rx="1.5" /><rect x="3" y="16" width="7" height="5" rx="1.5" /></Icon>
);
export const TasksIcon = () => (
  <Icon><path d="M9 11l2.5 2.5L16 9" /><rect x="3" y="3" width="18" height="18" rx="4" /></Icon>
);
export const CalendarIcon = () => (
  <Icon><rect x="3" y="5" width="18" height="16" rx="3" /><path d="M3 10h18M8 3v4M16 3v4" /></Icon>
);
export const ProjectsIcon = () => (
  <Icon><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></Icon>
);
export const NotesIcon = () => (
  <Icon><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5M9 13h6M9 17h4" /></Icon>
);
export const HoursIcon = () => (
  <Icon><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></Icon>
);
export const TemplatesIcon = () => (
  <Icon><rect x="3" y="6" width="18" height="12" rx="2.5" /><path d="M7 10h.01M11 10h.01M15 10h.01M8 14h8" /></Icon>
);
export const SettingsIcon = () => (
  <Icon><circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" /></Icon>
);
export const ProjectIcon = () => (
  <Icon size={16}><circle cx="12" cy="12" r="4" /></Icon>
);
export const SearchIcon = () => (
  <Icon size={18}><circle cx="11" cy="11" r="7" /><path d="M20 20l-3.5-3.5" /></Icon>
);
export const PlusIcon = () => (
  <Icon size={16}><path d="M12 5v14M5 12h14" /></Icon>
);
export const WarningIcon = () => (
  <Icon size={16}><path d="M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z" /><path d="M12 9v4M12 17h.01" /></Icon>
);

/** The Redflow "R" on a red tile, for the sidebar. */
export const Logo = () => (
  <svg className="logo" width="30" height="30" viewBox="0 0 100 100" aria-hidden="true" focusable="false">
    <defs><clipPath id="logo-tile"><rect width="100" height="100" rx="22" /></clipPath></defs>
    <g clipPath="url(#logo-tile)">
      <rect width="100" height="100" fill="#b13030" />
      <path d="M32 82V24h18a16 16 0 0 1 0 32H38M48 56c10 4 18 22 26 36c6 10 18 15 36 16" fill="none" stroke="#ffffff"
        strokeWidth="13" strokeLinecap="round" strokeLinejoin="round" />
    </g>
  </svg>
);

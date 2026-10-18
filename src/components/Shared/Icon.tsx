import type { CSSProperties, ReactElement } from 'react';

interface IconProps {
  name: string;
  spin?: boolean;
  className?: string;
  size?: number;
  style?: CSSProperties;
  onClick?: () => void;
}

// 16x16 SVG icon paths matching standard VS Code codicon designs
const ICONS: Record<string, ReactElement> = {
  checklist: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M14.5 2h-13l-.5.5v11l.5.5h13l.5-.5v-11l-.5-.5zm-.5 11H2V3h12v10zM5.354 5.646L3.5 7.5l-.354-.354-.707.708.707.707.354.354.354-.354 2.213-2.213-.713-.708zm2.146.854h5v1h-5v-1zm0 3h5v1h-5v-1zm-4.5 1.5l1.854-1.854.707.708-2.207 2.207-.354.354-.354-.354-.707-.707.707-.708.354.354z"
      fill="currentColor"
    />
  ),
  close: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 7.293l4.146-4.147.708.708L8.707 8l4.147 4.146-.708.708L8 8.707l-4.146 4.147-.708-.708L7.293 8 3.146 3.854l.708-.708L8 7.293z"
      fill="currentColor"
    />
  ),
  'git-commit': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8.5 5.048a3.502 3.502 0 0 0-3 0V2.5H4.5v2.548a3.502 3.502 0 0 0 0 5.904V13.5h1V10.95a3.502 3.502 0 0 0 3 0V13.5h1V10.95a3.502 3.502 0 0 0 0-5.904V2.5h-1v2.548zM5 8a2 2 0 1 1 4 0 2 2 0 0 1-4 0z"
      fill="currentColor"
    />
  ),
  search: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M11.5 7a4.5 4.5 0 1 1-9 0 4.5 4.5 0 0 1 9 0zm-.82 4.386a5.5 5.5 0 1 1 .708-.708l3.966 3.966-.708.708-3.966-3.966z"
      fill="currentColor"
    />
  ),
  account: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M10 4a2 2 0 1 1-4 0 2 2 0 0 1 4 0zm1 0a3 3 0 1 0-6 0 3 3 0 0 0 6 0zm-8 8.5C3 10.567 5.239 9 8 9s5 1.567 5 3.5V14H3v-1.5zm1 .5v.5h8v-.5c0-1.38-2.015-2.5-4-2.5s-4 1.12-4 2.5z"
      fill="currentColor"
    />
  ),
  check: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M13.854 3.646a.5.5 0 0 1 0 .708l-7.5 7.5a.5.5 0 0 1-.708 0l-3.5-3.5a.5.5 0 1 1 .708-.708L6 11.293l7.146-7.147a.5.5 0 0 1 .708 0z"
      fill="currentColor"
    />
  ),
  'check-all': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M12.354 3.646a.5.5 0 0 1 0 .708l-6 6a.5.5 0 0 1-.708 0l-2.5-2.5a.5.5 0 1 1 .708-.708L6 9.293l5.646-5.647a.5.5 0 0 1 .708 0zm3 2a.5.5 0 0 1 0 .708l-6 6a.5.5 0 0 1-.708 0l-1-1a.5.5 0 1 1 .708-.708L9 11.293l5.646-5.647a.5.5 0 0 1 .708 0z"
      fill="currentColor"
    />
  ),
  copy: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M4 2h7l.5.5V4h2l.5.5v9l-.5.5h-7l-.5-.5V12H4l-.5-.5v-9L4 2zm1 9h2v1h6V5h-1v5l-.5.5H5v.5zm5-2V3H4v8h6V9z"
      fill="currentColor"
    />
  ),
  'diff-multiple': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M1 2.5l.5-.5h7l.5.5V4H7V3H2v8h1v1H1.5l-.5-.5v-9zM4 5.5l.5-.5h7l.5.5V7h-2V6H5v8h1v1H4.5l-.5-.5v-9zM8 8.5l.5-.5h6l.5.5v6l-.5.5h-6l-.5-.5v-6zm6 6V9H9v5h5z"
      fill="currentColor"
    />
  ),
  'arrow-swap': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M4.5 2l.354.146 3 3-.708.708L5 3.707V10H4V3.707L1.854 5.854l-.708-.708 3-3L4.5 2zm7 12l-.354-.146-3-3 .708-.708L11 12.293V6h1v6.293l2.146-2.147.708.708-3 3-.354.146z"
      fill="currentColor"
    />
  ),
  'chevron-down': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M7.646 10.854l-4.5-4.5.708-.708L8 9.793l4.146-4.147.708.708-4.5 4.5-.708 0z"
      fill="currentColor"
    />
  ),
  'chevron-right': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M5.146 3.646l4.5 4.5v.708l-4.5 4.5-.708-.708L8.793 8 4.438 4.354l.708-.708z"
      fill="currentColor"
    />
  ),
  filter: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M14.5 2h-13l-.5.5v1.293l4.5 4.5V14l.5.5h2l.5-.5V8.293l4.5-4.5V2.5l-.5-.5zm-.5 1.5v.293L9.5 8.293V13.5h-1V8.293L4 3.793V3.5h10z"
      fill="currentColor"
    />
  ),
  'filter-filled': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M1 2.5l.5-.5h13l.5.5v1.293l-4.5 4.5V14l-.5.5h-2l-.5-.5V8.293l-4.5-4.5V2.5z"
      fill="currentColor"
    />
  ),
  'git-compare': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M3.5 1a2.5 2.5 0 0 0-.5 4.95V10.05a2.5 2.5 0 1 0 1 0V5.95A2.5 2.5 0 0 0 3.5 1zm0 1a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm0 9a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm9-10a2.5 2.5 0 0 0-2.5 2.5c0 .35.07.68.2.98L7.5 7.18V6H6.5v2.5l.5.5h2.5V8H8.21l2.71-2.71c.18.06.37.09.58.09a2.5 2.5 0 1 0 1-4.88zm0 1a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z"
      fill="currentColor"
    />
  ),
  github: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 1C4.134 1 1 4.134 1 8c0 3.093 2.006 5.718 4.788 6.644.35.064.478-.152.478-.337 0-.166-.006-.606-.01-1.19-1.947.423-2.358-.939-2.358-.939-.319-.809-.778-1.024-.778-1.024-.636-.435.048-.426.048-.426.703.05 1.073.722 1.073.722.625 1.07 1.638.761 2.037.582.063-.453.245-.762.446-.938-1.554-.177-3.188-.777-3.188-3.459 0-.764.273-1.389.72-1.878-.072-.177-.312-.889.069-1.853 0 0 .588-.188 1.925.717.558-.155 1.157-.233 1.752-.236.595.003 1.194.081 1.753.236 1.336-.905 1.923-.717 1.923-.717.382.964.142 1.676.07 1.853.448.489.719 1.114.719 1.878 0 2.689-1.636 3.28-3.195 3.453.251.216.475.643.475 1.296 0 .935-.008 1.69-.008 1.919 0 .187.126.405.483.336C12.996 13.715 15 11.091 15 8c0-3.866-3.134-7-7-7z"
      fill="currentColor"
    />
  ),
  'git-merge': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M10.5 2a2.5 2.5 0 0 0-.5 4.95v1.26a3.5 3.5 0 0 1-1.5 2.87L6.5 12.5V5.95a2.5 2.5 0 1 0-1 0v6.1A2.5 2.5 0 1 0 6.5 14h.02l2.6-1.82A4.5 4.5 0 0 0 11 8.5v-1.55a2.5 2.5 0 0 0-.5-4.95zm0 1a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM5.5 3a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm0 9a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z"
      fill="currentColor"
    />
  ),
  warning: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M7.56 1.44a.5.5 0 0 1 .88 0l6.5 12.5a.5.5 0 0 1-.44.73H1.5a.5.5 0 0 1-.44-.73l6.5-12.5zM8 3.12L2.34 13.67h11.32L8 3.12zM7.5 6h1v4h-1V6zm0 5h1v1h-1v-1z"
      fill="currentColor"
    />
  ),
  'link-external': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M1.5 2.5l.5-.5h5l.5.5v1l-.5.5H3v9h9v-4l.5-.5h1l.5.5v5l-.5.5h-11l-.5-.5v-11zM9 2l.5-.5h5l.5.5v5l-.5.5h-1l-.5-.5V4.707L7.854 9.854l-.708-.708L12.293 4H9.5l-.5-.5V2z"
      fill="currentColor"
    />
  ),
  edit: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M13.23 1l2.77 2.77-9.54 9.54-3.46.69.69-3.46L13.23 1zM2 14v1h1l.3-.06-1.24-1.24L2 14zm2.14-.37l-1.77-1.77 8.13-8.13 1.77 1.77-8.13 8.13z"
      fill="currentColor"
    />
  ),
  'list-flat': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M2 3h12v1H2V3zm0 4h12v1H2V7zm0 4h12v1H2v-1z"
      fill="currentColor"
    />
  ),
  'list-tree': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M2 2h4v2H2V2zm0 5h4v2H2V7zm5 1h7v1H7V8zm-5 4h4v2H2v-2zm5 1h7v1H7v-1zM7 3h7v1H7V3z"
      fill="currentColor"
    />
  ),
  diff: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M14.5 2h-13l-.5.5v11l.5.5h13l.5-.5v-11l-.5-.5zM14 13H2V3h12v10zM5 8h6v1H5V8zm0-3h6v1H5V5z"
      fill="currentColor"
    />
  ),
  'diff-unified': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M1 2.5l.5-.5h13l.5.5v11l-.5.5h-13l-.5-.5v-11zM2 3v10h12V3H2zm2 2h8v1H4V5zm0 3h8v1H4V8zm0 3h5v1H4v-1z"
      fill="currentColor"
    />
  ),
  'diff-split': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M1 2.5l.5-.5h13l.5.5v11l-.5.5h-13l-.5-.5v-11zM2 3v10h5V3H2zm6 10h6V3H8v10z"
      fill="currentColor"
    />
  ),
  wand: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M14.71 2.29a1 1 0 0 0-1.42 0L8.5 7.09 9.91 8.5l4.8-4.79a1 1 0 0 0 0-1.42zM7.5 8.09L2.29 13.3a1 1 0 0 0 0 1.41l.5.5a1 1 0 0 0 1.42 0L9.41 10 7.5 8.09zM4 3h1v2H4V3zm7 8h1v2h-1v-2zm-3-8h2v1H8V3zM3 7h2v1H3V7z"
      fill="currentColor"
    />
  ),
  'arrow-down': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 12.293l4.146-4.147.708.708-5 5L7.5 14l-.354-.146-5-5 .708-.708L7 12.293V2h1v10.293z"
      fill="currentColor"
    />
  ),
  'arrow-up': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 3.707l4.146 4.147.708-.708-5-5L7.5 2l-.354.146-5 5 .708.708L7 3.707V14h1V3.707z"
      fill="currentColor"
    />
  ),
  gripper: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M5 4h2v2H5V4zm4 0h2v2H9V4zm-4 4h2v2H5V8zm4 0h2v2H9V8zm-4 4h2v2H5v-2zm4 0h2v2H9v-2z"
      fill="currentColor"
    />
  ),
  'star-full': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 1.5l1.8 4.2 4.6.4-3.5 3 1.1 4.5L8 11.2l-4 2.4 1.1-4.5-3.5-3 4.6-.4L8 1.5z"
      fill="currentColor"
    />
  ),
  worktree: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M2.5 3.5l.5-.5h4l.5.5V5h4l.5.5v7l-.5.5h-9l-.5-.5v-9zM3 6v6h8V6H3zm4-2H3v1h4V4z"
      fill="currentColor"
    />
  ),
  'list-filter': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M2 3h12v1H2V3zm2 4h8v1H4V7zm2 4h4v1H6v-1z"
      fill="currentColor"
    />
  ),
  discard: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M13.5 3h-3V2l-.5-.5h-4l-.5.5v1h-3l-.5.5v1l.5.5h1v8l.5.5h7l.5-.5V5h1l.5-.5v-1l-.5-.5zM6.5 2.5h3V3h-3v-.5zM11 12.5H5V5h6v7.5z"
      fill="currentColor"
    />
  ),
  ellipsis: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M4 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0zm5.5 0a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0zm5.5 0a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0z"
      fill="currentColor"
    />
  ),
  'git-branch': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M10.5 2a2.5 2.5 0 0 0-.5 4.95v1.26a3.5 3.5 0 0 1-1.5 2.87L6.5 12.5V5.95a2.5 2.5 0 1 0-1 0v6.1A2.5 2.5 0 1 0 6.5 14h.02l2.6-1.82A4.5 4.5 0 0 0 11 8.5v-1.55a2.5 2.5 0 0 0-.5-4.95zm0 1a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM5.5 3a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm0 9a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z"
      fill="currentColor"
    />
  ),
  'git-stash': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M2.5 3h11l.5.5v2l-.5.5h-11l-.5-.5v-2l.5-.5zm.5 2h10V4H3v1zm0 2h10l.5.5v2l-.5.5H3l-.5-.5v-2l.5-.5zm.5 2h9V8H3.5v1zm.5 2h8l.5.5v2l-.5.5H4l-.5-.5v-2l.5-.5zm.5 2h7v-1h-7v1z"
      fill="currentColor"
    />
  ),
  loading: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 1a7 7 0 1 0 7 7h-1.5A5.5 5.5 0 1 1 8 2.5V1z"
      fill="currentColor"
    />
  ),
  refresh: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M13.65 3.35A7.002 7.002 0 0 0 2 8h1.5a5.5 5.5 0 1 1 1.61 3.89l-1.46 1.46h4.5V8.85l-1.59 1.59A7 7 0 0 0 13.65 3.35z"
      fill="currentColor"
    />
  ),
  'repo-fetch': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 1.5a6.5 6.5 0 1 0 6.5 6.5H13a5 5 0 1 1-1.46-3.54L10 6h4.5V1.5L13 3A6.47 6.47 0 0 0 8 1.5z"
      fill="currentColor"
    />
  ),
  'repo-pull': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 1.5a6.5 6.5 0 1 0 6.5 6.5h-1a5.5 5.5 0 1 1-5.5-5.5v2.793l1.646-1.647.708.708-2.5 2.5L7.5 7l-.354-.146-2.5-2.5.708-.708L7 5.293V1.5h1z"
      fill="currentColor"
    />
  ),
  'repo-push': (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 14.5a6.5 6.5 0 1 0-6.5-6.5h1a5.5 5.5 0 1 1 5.5 5.5v-2.793l-1.646 1.647-.708-.708 2.5-2.5L8.5 9l.354.146 2.5 2.5-.708.708L9 10.707V14.5H8z"
      fill="currentColor"
    />
  ),
  add: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 3.5a.5.5 0 0 1 .5.5v3.5H12a.5.5 0 0 1 0 1H8.5V12a.5.5 0 0 1-1 0V8.5H4a.5.5 0 0 1 0-1h3.5V4a.5.5 0 0 1 .5-.5z"
      fill="currentColor"
    />
  ),
  folder: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M14.5 4h-6l-.5-.5-1-1-.5-.5h-4l-.5.5v9l.5.5h12l.5-.5v-7l-.5-.5zM14 11H3V3h3.293l1 1H14v7z"
      fill="currentColor"
    />
  ),
  json: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M4.5 3H3v1h1.5A1.5 1.5 0 0 1 6 5.5v1.25A1.25 1.25 0 0 0 7.25 8 1.25 1.25 0 0 0 6 9.25V10.5A1.5 1.5 0 0 1 4.5 12H3v1h1.5A2.5 2.5 0 0 0 7 10.5v-.95A2.25 2.25 0 0 1 8 8a2.25 2.25 0 0 1-1-1.55V5.5A2.5 2.5 0 0 0 4.5 3zm7 0H13v1h-1.5A1.5 1.5 0 0 0 10 5.5v1.25A1.25 1.25 0 0 0 8.75 8 1.25 1.25 0 0 0 10 9.25V10.5a1.5 1.5 0 0 0 1.5 1.5H13v1h-1.5A2.5 2.5 0 0 1 9 10.5v-.95A2.25 2.25 0 0 0 8 8a2.25 2.25 0 0 0 1-1.55V5.5A2.5 2.5 0 0 1 11.5 3z"
      fill="currentColor"
    />
  ),
  save: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M13.5 2l.354.146 1 1 .146.354V13.5l-.5.5h-13l-.5-.5v-11l.5-.5h12zm-.5 1h-1v3H4V3H3v10h1v-4h8v4h1V3.5l-.5-.5zM5 3v2h6V3H5zm6 7H5v3h6v-3z"
      fill="currentColor"
    />
  ),
  sparkle: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M8 1l1.5 4.5L14 7l-4.5 1.5L8 13l-1.5-4.5L2 7l4.5-1.5L8 1z"
      fill="currentColor"
    />
  ),
  trash: (
    <path
      fillRule="evenodd"
      clipRule="evenodd"
      d="M11 3h3v1h-1v9.5l-.5.5h-9l-.5-.5V4H2V3h3V1.5l.5-.5h5l.5.5V3zM6 2v1h4V2H6zm6 2H4v9h8V4zM6 6h1v5H6V6zm3 0h1v5H9V6z"
      fill="currentColor"
    />
  ),
};

export function Icon({ name, spin, className = '', size = 16, style, onClick }: IconProps) {
  const icon = ICONS[name] ?? (
    <circle cx="8" cy="8" r="4" fill="currentColor" />
  );

  const classes = [
    'icon',
    `icon-${name}`,
    spin ? 'spin' : '',
    className,
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <svg
      className={classes}
      width={size}
      height={size}
      viewBox="0 0 16 16"
      style={{ display: 'inline-block', verticalAlign: 'middle', flexShrink: 0, ...style }}
      aria-hidden="true"
      onClick={onClick}
    >
      {icon}
    </svg>
  );
}

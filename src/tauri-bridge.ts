import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { writeText } from '@tauri-apps/plugin-clipboard-manager';
import { open as openDialog } from '@tauri-apps/plugin-dialog';

import type {
  Action,
  BranchLog,
  CommitDetail,
  ComparedRef,
  CompareMode,
  Comparison,
  DiffSource,
  FileChange,
  FileHunks,
  FilePatch,
  FilesLayout,
  Filter,
  HostMessage,
  RepoInfo,
  RepoState,
  Scope,
  Search,
  SetupPatterns,
  SetupPreview,
  SetupTarget,
  SyncAction,
  UiCommand,
  WebviewMessage,
  WorktreeSetupInfo,
  FileBlameResult,
} from './shared/protocol';

export type UiEvent =
  | { type: 'openCommit'; hash: string }
  | { type: 'openCompare'; from?: ComparedRef; to?: ComparedRef }
  | { type: 'openChanges' }
  | { type: 'openBlame'; path: string; revision?: string }
  | { type: 'prompt'; title: string; placeholder?: string; onConfirm: (val: string) => void };

const uiListeners = new Set<(event: UiEvent) => void>();

export function onUiEvent(listener: (event: UiEvent) => void): () => void {
  uiListeners.add(listener);
  return () => {
    uiListeners.delete(listener);
  };
}

export function emitUiEvent(event: UiEvent) {
  for (const listener of uiListeners) {
    listener(event);
  }
}

/**
 * Backend interface exposing all operations available to the frontend.
 * Each method invokes the corresponding Tauri Rust command.
 */
export const backend = {
  // State
  ready: (): Promise<void> => invoke('ready'),
  refresh: (): Promise<void> => invoke('refresh'),
  getRepos: (): Promise<RepoInfo[]> => invoke<RepoInfo[]>('get_repos'),
  getState: (): Promise<RepoState | null> => invoke<RepoState | null>('get_state'),
  selectRepo: (root: string): Promise<RepoState> => invoke<RepoState>('select_repo', { root }),
  openInNewWindow: (path: string): Promise<void> => invoke('open_in_new_window', { path }),

  // Focus & Visibility
  focus: (focused: boolean): Promise<void> => invoke('focus', { focused }),

  // Commits & Log
  loadMore: (): Promise<RepoState> => invoke<RepoState>('load_more'),
  getLog: (limit: number): Promise<BranchLog> => invoke<BranchLog>('get_log', { limit }),
  getDetail: (hash: string): Promise<CommitDetail | null> => invoke<CommitDetail | null>('get_detail', { hash }),
  getPatch: (hash: string): Promise<FilePatch[] | null> => invoke<FilePatch[] | null>('get_patch', { hash }),
  openCommit: (hash: string): Promise<void> => {
    emitUiEvent({ type: 'openCommit', hash });
    return Promise.resolve();
  },
  reveal: (hash: string): Promise<void> => invoke('reveal', { hash }),
  show: (hash: string): Promise<void> => invoke('show', { hash }),
  goTo: (revision: string): Promise<void> => invoke('go_to', { revision }),
  setFilesLayout: (layout: FilesLayout): Promise<void> => invoke('set_files_layout', { layout }),

  // Operations
  sync: (action: SyncAction): Promise<void> => invoke('sync_action', { action }),
  action: (action: Action): Promise<void> => invoke('git_action', { action }),
  cherryPickMultiple: (hashes: string[]): Promise<void> => invoke('cherry_pick_multiple', { hashes }),
  interactiveCherryPick: (items: Array<{ hash: string; action: 'pick' | 'reword' | 'drop'; message?: string }>): Promise<void> =>
    invoke('interactive_cherry_pick', { items }),
  rewordCommit: (hash: string, message: string): Promise<void> =>
    invoke('reword_commit', { hash, message }),
  stashPush: (paths?: string[], staged?: boolean, message?: string): Promise<void> =>
    invoke('stash_push', { paths, staged, message }),
  revertMultiple: (hashes: string[]): Promise<void> => invoke('revert_multiple', { hashes }),
  cloneRepo: (url: string, targetDir: string, recurse?: boolean, inBackground?: boolean): Promise<string> =>
    invoke<string>('clone_repo', { url, targetDir, recurse, inBackground }),
  getAppConfig: (): Promise<any> => invoke<any>('get_app_config'),
  setAppConfigKey: (key: string, value: unknown): Promise<any> =>
    invoke<any>('set_app_config_key', { key, value }),

  // Staging shortcuts
  stage: (paths: string[]): Promise<void> => invoke('stage', { paths }),
  unstage: (paths: string[]): Promise<void> => invoke('unstage', { paths }),
  discard: (paths: string[]): Promise<void> => invoke('discard', { paths }),
  stageAll: (): Promise<void> => invoke('stage_all'),
  unstageAll: (): Promise<void> => invoke('unstage_all'),
  discardAll: (): Promise<void> => invoke('discard_all'),
  commitChanges: (message: string, amend?: boolean): Promise<void> => invoke('commit_changes', { message, amend: !!amend }),
  stageHunk: (path: string, patch: string): Promise<void> => invoke('stage_hunk', { path, patch }),
  unstageHunk: (path: string, patch: string): Promise<void> => invoke('unstage_hunk', { path, patch }),
  discardHunk: (path: string, patch: string): Promise<void> => invoke('discard_hunk', { path, patch }),

  // Filters & Scopes
  setFilter: (filter: Filter | null): Promise<void> => invoke('set_filter', { filter }),
  setScope: (scope: Scope | null): Promise<void> => invoke('set_scope', { scope }),
  setFavorite: (ref: string, favorite: boolean): Promise<void> => invoke('set_favorite', { ref, favorite }),

  // Search
  find: (search: Search): Promise<string[]> => invoke<string[]>('find_commits', { search }),

  // Diff & Hunks
  getFileDiff: (source: DiffSource, file: FileChange): Promise<string> => invoke<string>('get_file_diff', { source, file }),
  getCommitDiff: (hash: string): Promise<FilePatch[]> => invoke<FilePatch[]>('get_commit_diff', { hash }),
  getFileBlame: (path: string, revision?: string): Promise<FileBlameResult> =>
    invoke<FileBlameResult>('get_file_blame', { path, revision }),
  getHunks: (path: string, staged: boolean): Promise<FileHunks | null> => invoke<FileHunks | null>('get_hunks', { path, staged }),
  openDiff: (source: DiffSource, file: FileChange): Promise<void> => invoke('open_diff', { source, file }),
  openChanges: (source: DiffSource, files: FileChange[], title: string): Promise<void> => invoke('open_changes', { source, files, title }),

  // Compare
  getComparison: (from: string, to: string): Promise<Comparison> => invoke<Comparison>('get_comparison', { from, to }),
  compare: (from?: ComparedRef): Promise<void> => invoke('compare', { from }),
  openCompare: (from: ComparedRef, to: ComparedRef): Promise<void> => invoke('open_compare', { from, to }),
  pickCompareSide: (side: 'from' | 'to'): Promise<void> => invoke('pick_compare_side', { side }),
  swapCompare: (): Promise<void> => invoke('swap_compare'),
  setCompareMode: (mode: CompareMode): Promise<void> => invoke('set_compare_mode', { mode }),
  setComparePath: (path: string | null): Promise<void> => invoke('set_compare_path', { path }),
  takeCompareFile: (file: FileChange): Promise<void> => invoke('take_compare_file', { file }),
  copyComparePatch: (): Promise<void> => invoke('copy_compare_patch'),
  openCompareOnGitHub: (): Promise<void> => invoke('open_compare_on_github'),

  // Commands & PR
  command: (command: UiCommand): Promise<void> => invoke('command', { command }),
  pullRequest: (branch: string): Promise<void> => invoke('pull_request', { branch }),

  // Worktree Setup
  getWorktreeSetup: (rescan?: boolean): Promise<WorktreeSetupInfo | null> => invoke<WorktreeSetupInfo | null>('get_worktree_setup', { rescan }),
  previewWorktreeSetup: (patterns: SetupPatterns): Promise<SetupPreview | null> => invoke<SetupPreview | null>('preview_worktree_setup', { patterns }),
  saveWorktreeSetup: (target: SetupTarget, patterns: SetupPatterns | null, alsoVSCode?: boolean): Promise<void> =>
    invoke('save_worktree_setup', { target, patterns, alsoVSCode }),
  editWorktreeSetup: (target: SetupTarget): Promise<void> => invoke('edit_worktree_setup', { target }),

  // Clipboard
  copy: async (text: string): Promise<void> => {
    try {
      await writeText(text);
    } catch {
      if (typeof navigator !== 'undefined' && navigator.clipboard) {
        await navigator.clipboard.writeText(text);
      }
    }
  },

  // Native File dialog
  openFolder: async (): Promise<string | null> => {
    try {
      const selected = await openDialog({
        directory: true,
        multiple: false,
        title: 'Open Git Repository',
      });
      if (typeof selected === 'string') {
        await invoke('select_repo', { root: selected });
        return selected;
      }
      return null;
    } catch {
      return invoke<string | null>('open_folder');
    }
  },
};

/**
 * Dispatches a WebviewMessage object to the matching backend method.
 * Provides backwards compatibility with VS Code's postMessage architecture.
 */
export async function post(message: WebviewMessage): Promise<void> {
  switch (message.type) {
    case 'ready':
      return backend.ready();
    case 'focus':
      return backend.focus(message.focused);
    case 'refresh':
      return backend.refresh();
    case 'loadMore':
      return void (await backend.loadMore());
    case 'getLog':
      return void (await backend.getLog(message.limit));
    case 'getDetail':
      return void (await backend.getDetail(message.hash));
    case 'getPatch':
      return void (await backend.getPatch(message.hash));
    case 'openCommit':
      emitUiEvent({ type: 'openCommit', hash: message.hash });
      return;
    case 'reveal':
      emitUiEvent({ type: 'openCommit', hash: message.hash });
      return;
    case 'setFilesLayout':
      return backend.setFilesLayout(message.layout);
    case 'getComparison':
      return void (await backend.getComparison(message.from, message.to));
    case 'compare':
      emitUiEvent({ type: 'openCompare', from: message.from });
      return;
    case 'openCompare':
      emitUiEvent({ type: 'openCompare', from: message.from, to: message.to });
      return;
    case 'pickCompareSide':
      return backend.pickCompareSide(message.side);
    case 'swapCompare':
      return backend.swapCompare();
    case 'setCompareMode':
      return backend.setCompareMode(message.mode);
    case 'setComparePath':
      return backend.setComparePath(message.path);
    case 'takeCompareFile':
      return backend.takeCompareFile(message.file);
    case 'copyComparePatch':
      return backend.copyComparePatch();
    case 'openCompareOnGitHub':
      return backend.openCompareOnGitHub();
    case 'show':
      return backend.show(message.hash);
    case 'selectRepo':
      return void (await backend.selectRepo(message.root));
    case 'getHunks':
      return void (await backend.getHunks(message.path, message.staged));
    case 'openDiff':
      emitUiEvent({ type: 'openChanges' });
      return backend.openDiff(message.source, message.file);
    case 'openChanges':
      emitUiEvent({ type: 'openChanges' });
      return backend.openChanges(message.source, message.files, message.title);
    case 'sync':
      return backend.sync(message.action);
    case 'action':
      try {
        const action = { ...message.action } as any;
        if (action.kind === 'createBranch' && (!action.name || action.name === 'new-branch')) {
          const name = window.prompt('Enter name for new branch:');
          if (!name || !name.trim()) return;
          action.name = name.trim();
        } else if (action.kind === 'renameBranch' && !action.newName) {
          const newName = window.prompt('Enter new branch name:', action.name);
          if (!newName || !newName.trim() || newName.trim() === action.name) return;
          action.newName = newName.trim();
        } else if (action.kind === 'createTag' && !action.name) {
          const name = window.prompt('Enter tag name:');
          if (!name || !name.trim()) return;
          action.name = name.trim();
        } else if (action.kind === 'deleteBranch') {
          if (!window.confirm(`Are you sure you want to delete branch "${action.name}"?`)) return;
        } else if (action.kind === 'deleteRemoteBranch') {
          if (!window.confirm(`Are you sure you want to delete remote branch "${action.name}"?`)) return;
        } else if (action.kind === 'deleteTag') {
          if (!window.confirm(`Are you sure you want to delete tag "${action.name}"?`)) return;
        } else if (action.kind === 'stashBranch' && !action.name) {
          const name = window.prompt('Enter branch name to create from stash:');
          if (!name || !name.trim()) return;
          action.name = name.trim();
        } else if (action.kind === 'reword' && !action.message) {
          const msg = window.prompt('Reword commit message:');
          if (!msg || !msg.trim()) return;
          action.message = msg.trim();
        }
        await backend.action(action);
        await backend.refresh();
      } catch (err) {
        alert(`Action failed: ${err}`);
      }
      return;
    case 'setFilter':
      return backend.setFilter(message.filter);
    case 'setScope':
      return backend.setScope(message.scope);
    case 'setFavorite':
      return backend.setFavorite(message.ref, message.favorite);
    case 'goTo':
      return backend.goTo(message.revision);
    case 'find':
      return void (await backend.find(message.search));
    case 'command':
      return backend.command(message.command);
    case 'pullRequest':
      return backend.pullRequest(message.branch);
    case 'getWorktreeSetup':
      return void (await backend.getWorktreeSetup(message.rescan));
    case 'previewWorktreeSetup':
      return void (await backend.previewWorktreeSetup(message.patterns));
    case 'saveWorktreeSetup':
      return backend.saveWorktreeSetup(message.target, message.patterns, message.alsoVSCode);
    case 'editWorktreeSetup':
      return backend.editWorktreeSetup(message.target);
    case 'copy':
      return backend.copy(message.text);
  }
}

/**
 * Subscribes to host backend messages and events.
 * Returns an unlisten function for cleanup.
 */
export function onBackendMessage(handler: (msg: HostMessage) => void): () => void {
  const unlistens: UnlistenFn[] = [];
  let disposed = false;

  const register = async () => {
    // Standard host message envelope
    const uHost = await listen<HostMessage>('host-message', (event) => {
      handler(event.payload);
    });
    if (disposed) {
      uHost();
      return;
    }
    unlistens.push(uHost);

    // Direct repo-state event
    const uState = await listen<RepoState | null>('repo-state', (event) => {
      handler({ type: 'state', state: event.payload });
    });
    if (disposed) {
      uState();
      return;
    }
    unlistens.push(uState);

    // Repo changed trigger -> fetch state
    const uChanged = await listen<void>('repo-changed', async () => {
      try {
        const state = await backend.getState();
        handler({ type: 'state', state });
      } catch (err) {
        console.error('Failed to get repo state on repo-changed event:', err);
      }
    });
    if (disposed) {
      uChanged();
      return;
    }
    unlistens.push(uChanged);
  };

  register();

  return () => {
    disposed = true;
    for (const u of unlistens) {
      u();
    }
    unlistens.length = 0;
  };
}

/** Alias for onBackendMessage to match VS Code webview onMessage */
export const onMessage = onBackendMessage;

const UI_STATE_KEY = 'gitardo_ui_state';

/** Small per-view UI state that survives view reloading (backed by localStorage). */
export function loadUiState<T extends object>(fallback: T): T {
  try {
    const raw = localStorage.getItem(UI_STATE_KEY);
    return raw ? { ...fallback, ...(JSON.parse(raw) as Partial<T>) } : fallback;
  } catch {
    return fallback;
  }
}

/** Adds to what the view remembers without wiping other parts. */
export function saveUiState(state: object): void {
  try {
    const current = loadUiState({});
    localStorage.setItem(UI_STATE_KEY, JSON.stringify({ ...current, ...state }));
  } catch {
    // Ignore localStorage write failures
  }
}

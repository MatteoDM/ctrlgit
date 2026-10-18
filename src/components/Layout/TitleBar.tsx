import type { RepoInfo, SyncAction } from '../../shared/protocol';
import { Icon } from '../Shared/Icon';
import { CustomSelect } from '../Shared/CustomSelect';

interface TitleBarProps {
  repoName?: string;
  branch: string | null;
  repos: RepoInfo[];
  currentRoot?: string;
  parentRepo?: RepoInfo | null;
  onSelectRepo: (root: string) => void;
  onOpenFolder: () => void;
  onClone?: () => void;
  onOpenPreferences?: () => void;
  onSync: (action: SyncAction) => void;
  onRefresh: () => void;
  loading: boolean;
  theme: 'dark' | 'light';
  onToggleTheme: () => void;
  inspectorOpen?: boolean;
  onToggleInspector?: () => void;
}

export function TitleBar({
  repoName,
  branch,
  repos,
  currentRoot,
  parentRepo,
  onSelectRepo,
  onOpenFolder,
  onClone,
  onOpenPreferences,
  onSync,
  onRefresh,
  loading,
  theme,
  onToggleTheme,
  inspectorOpen,
  onToggleInspector,
}: TitleBarProps) {
  return (
    <header className="titlebar">
      {/* Left: Brand & Repository Selector */}
      <div className="titlebar-left">
        <div className="app-brand" title="Gitardo Standalone">
          <Icon name="git-commit" size={18} />
          <span>Gitardo</span>
        </div>

        {parentRepo && (
          <button
            className="toolbar-btn back-parent-btn"
            onClick={() => onSelectRepo(parentRepo.root)}
            title={`Back to main repository (${parentRepo.name})`}
            style={{
              background: 'var(--accent)',
              color: '#fff',
              fontWeight: 500,
            }}
          >
            <Icon name="arrow-left" size={13} />
            <span>Back to {parentRepo.name}</span>
          </button>
        )}

        <CustomSelect
          value={currentRoot ?? ''}
          placeholder={repoName || 'Open Repository...'}
          icon="folder"
          options={repos.map((r) => ({
            value: r.root,
            label: r.name,
            icon: 'repo',
          }))}
          onChange={onSelectRepo}
          footerAction={{
            label: 'Open Repository Folder...',
            icon: 'folder',
            onClick: onOpenFolder,
          }}
        />

        <button
          className="toolbar-btn icon-only"
          onClick={onOpenFolder}
          title="Open another repository folder..."
        >
          <Icon name="add" size={14} />
        </button>

        {onClone && (
          <button
            className="toolbar-btn icon-only"
            onClick={onClone}
            title="Clone repository..."
          >
            <Icon name="repo-clone" size={14} />
          </button>
        )}
      </div>

      {/* Center: Branch Information & Main Sync Actions */}
      <div className="titlebar-center">
        {branch && (
          <div
            className="toolbar-btn"
            style={{ fontWeight: 600, border: 'none', background: 'transparent' }}
            title={`Checked out branch: ${branch}`}
          >
            <Icon name="git-branch" size={14} />
            <span>{branch}</span>
          </div>
        )}

        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            className="toolbar-btn"
            onClick={() => onSync('fetch')}
            disabled={loading || !currentRoot}
            title="Fetch from all remotes"
          >
            <Icon name="repo-fetch" size={14} />
            <span>Fetch</span>
          </button>

          <button
            className="toolbar-btn"
            onClick={() => onSync('pull')}
            disabled={loading || !currentRoot}
            title="Pull changes"
          >
            <Icon name="repo-pull" size={14} />
            <span>Pull</span>
          </button>

          <button
            className="toolbar-btn"
            onClick={() => onSync('push')}
            disabled={loading || !currentRoot}
            title="Push commits to upstream"
          >
            <Icon name="repo-push" size={14} />
            <span>Push</span>
          </button>

          <button
            className="toolbar-btn icon-only"
            onClick={onRefresh}
            disabled={loading}
            title="Refresh repository"
          >
            <Icon name={loading ? 'loading' : 'refresh'} spin={loading} size={14} />
          </button>
        </div>
      </div>

      {/* Right: Theme Toggle & Options */}
      <div className="titlebar-right">
        {onToggleInspector && (
          <button
            className={`toolbar-btn icon-only ${inspectorOpen ? 'active' : ''}`}
            onClick={onToggleInspector}
            title={inspectorOpen ? 'Hide Inspector Panel' : 'Show Inspector Panel'}
          >
            <Icon name="layout-sidebar-right" size={14} />
          </button>
        )}
        {onOpenPreferences && (
          <button
            className="toolbar-btn icon-only"
            onClick={onOpenPreferences}
            title="Preferences"
          >
            <Icon name="gear" size={14} />
          </button>
        )}
        <button
          className="toolbar-btn icon-only"
          onClick={onToggleTheme}
          title={`Switch to ${theme === 'dark' ? 'light' : 'dark'} theme`}
        >
          <Icon name={theme === 'dark' ? 'sparkle' : 'checklist'} size={14} />
        </button>
      </div>
    </header>
  );
}

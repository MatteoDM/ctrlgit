import type { RepoState } from '../../shared/protocol';
import { Icon } from '../Shared/Icon';

interface StatusBarProps {
  state: RepoState | null;
  loading: boolean;
  onRefresh: () => void;
}

export function StatusBar({ state, loading, onRefresh }: StatusBarProps) {
  if (!state) {
    return (
      <footer className="statusbar">
        <div className="statusbar-left">
          <span>Ready</span>
        </div>
        <div className="statusbar-right">
          <span>Gitardo v0.1.0</span>
        </div>
      </footer>
    );
  }

  const currentBranch = state.branches.find((b) => b.current);
  const upstream = currentBranch?.upstream;

  return (
    <footer className="statusbar">
      <div className="statusbar-left">
        {/* Branch */}
        <div
          className="statusbar-item"
          title={`Checked out branch: ${state.branch ?? 'DETACHED'}`}
        >
          <Icon name="git-branch" size={12} />
          <span>{state.branch ?? 'DETACHED'}</span>
        </div>

        {/* Sync status */}
        {upstream && (
          <div
            className="statusbar-item"
            title={`Upstream: ${upstream.name}`}
          >
            <Icon name="arrow-swap" size={12} />
            <span>
              {upstream.ahead > 0 && `↑${upstream.ahead} `}
              {upstream.behind > 0 && `↓${upstream.behind} `}
              {upstream.ahead === 0 && upstream.behind === 0 && 'In sync'}
            </span>
          </div>
        )}

        {/* Working changes */}
        <div
          className="statusbar-item"
          title={`${state.changes} uncommitted files`}
        >
          <Icon name="diff" size={12} />
          <span>
            {state.changes === 0
              ? 'Working tree clean'
              : `${state.changes} change${state.changes === 1 ? '' : 's'}`}
          </span>
        </div>
      </div>

      <div className="statusbar-right">
        {/* Repo root */}
        <div className="statusbar-item muted" title={state.root}>
          <span>{state.name || state.root}</span>
        </div>

        {/* Refresh status */}
        <div
          className="statusbar-item"
          onClick={onRefresh}
          title="Click to refresh"
        >
          <Icon
            name={loading ? 'loading' : 'check'}
            spin={loading}
            size={12}
          />
          <span>{loading ? 'Updating...' : 'Ready'}</span>
        </div>
      </div>
    </footer>
  );
}

import { useCallback, useEffect, useState } from 'react';
import type { Action, Filter, RepoState, Scope, SyncAction } from '../shared/protocol';
import { WORKTREE } from '../shared/protocol';
import { GraphLayout } from '../shared/graph';
import { backend, onBackendMessage } from '../tauri-bridge';

function processRows(rawState: RepoState): RepoState {
  const layout = new GraphLayout();
  const rows = rawState.rows.map((row) => ({
    ...row,
    graph: row.hash === WORKTREE ? row.graph : layout.next(row.hash, row.parents),
  }));
  return { ...rawState, rows };
}

export interface UseRepositoryResult {
  state: RepoState | null;
  loading: boolean;
  error: string | null;
  refresh: () => Promise<void>;
  selectRepo: (root: string) => Promise<void>;
  openFolder: () => Promise<string | null>;
  sync: (action: SyncAction) => Promise<void>;
  performAction: (action: Action) => Promise<void>;
  setFilter: (filter: Filter | null) => Promise<void>;
  setScope: (scope: Scope | null) => Promise<void>;
  loadMore: () => Promise<void>;
}

export function useRepository(): UseRepositoryResult {
  const [state, setState] = useState<RepoState | null>(null);
  const [loading, setLoading] = useState<boolean>(true);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setLoading(true);
      setError(null);
      await backend.refresh();
      const updated = await backend.getState();
      if (updated) {
        setState(processRows(updated));
      }
    } catch (err) {
      console.error('Failed to refresh repository:', err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  const selectRepo = useCallback(async (root: string) => {
    try {
      setLoading(true);
      setError(null);
      const updated = await backend.selectRepo(root);
      setState(processRows(updated));
    } catch (err) {
      console.error('Failed to select repository:', err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  const openFolder = useCallback(async (): Promise<string | null> => {
    try {
      const selected = await backend.openFolder();
      if (selected) {
        await selectRepo(selected);
      }
      return selected;
    } catch (err) {
      console.error('Failed to open folder:', err);
      setError(err instanceof Error ? err.message : String(err));
      return null;
    }
  }, [selectRepo]);

  const sync = useCallback(async (action: SyncAction) => {
    try {
      setLoading(true);
      await backend.sync(action);
    } catch (err) {
      console.error(`Failed to perform sync (${action}):`, err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  const performAction = useCallback(async (action: Action) => {
    try {
      setLoading(true);
      setError(null);
      await backend.action(action);
      await refresh();
    } catch (err) {
      console.error(`Failed to perform git action (${action.kind}):`, err);
      const msg = err instanceof Error ? err.message : String(err);
      setError(msg);
      alert(`Git action failed: ${msg}`);
    } finally {
      setLoading(false);
    }
  }, [refresh]);

  const setFilter = useCallback(async (filter: Filter | null) => {
    try {
      await backend.setFilter(filter);
    } catch (err) {
      console.error('Failed to set filter:', err);
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const setScope = useCallback(async (scope: Scope | null) => {
    try {
      await backend.setScope(scope);
    } catch (err) {
      console.error('Failed to set scope:', err);
      setError(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const loadMore = useCallback(async () => {
    try {
      setLoading(true);
      const updated = await backend.loadMore();
      if (updated) {
        setState(processRows(updated));
      }
    } catch (err) {
      console.error('Failed to load more commits:', err);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  // Set up host message listener & fetch initial state
  useEffect(() => {
    let mounted = true;

    const unlisten = onBackendMessage((msg) => {
      if (!mounted) return;

      if (msg.type === 'state') {
        if (!msg.state) {
          setState(null);
          return;
        }

        if (msg.sameRows) {
          setState((prev) => {
            if (!prev || !msg.state) return msg.state ? processRows(msg.state) : null;
            const existingNonWorktreeRows = prev.rows.filter((r) => r.hash !== WORKTREE);
            return processRows({
              ...msg.state,
              rows: [...msg.state.rows, ...existingNonWorktreeRows],
            });
          });
        } else {
          setState(processRows(msg.state));
        }
        setLoading(false);
      }
    });

    const init = async () => {
      try {
        setLoading(true);
        await backend.ready();
        let initial = await backend.getState();
        if (!initial) {
          const repos = await backend.getRepos();
          if (repos.length > 0) {
            initial = await backend.selectRepo(repos[0].root);
          }
        }
        if (mounted && initial) {
          setState(processRows(initial));
        }
      } catch (err) {
        if (mounted) {
          console.warn('Initial state fetch error:', err);
        }
      } finally {
        if (mounted) {
          setLoading(false);
        }
      }
    };

    init();

    return () => {
      mounted = false;
      unlisten();
    };
  }, []);

  return {
    state,
    loading,
    error,
    refresh,
    selectRepo,
    openFolder,
    sync,
    performAction,
    setFilter,
    setScope,
    loadMore,
  };
}

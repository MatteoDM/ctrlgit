import { useCallback, useEffect, useState } from 'react';
import type { CommitDetail, DiffSource, FileChange, RepoState } from '../../shared/protocol';
import { fullDate, relativeTime, shortHash } from '../../utils/format';
import { backend } from '../../tauri-bridge';
import { Icon } from '../Shared/Icon';
import { useMenu } from '../Shared/ContextMenu';
import { FileTreeView } from '../Shared/FileTreeView';

interface InspectorPanelProps {
  state: RepoState;
  selectedHash: string | null;
  commitDetail: CommitDetail | null;
  loadingCommitDetail: boolean;
  selectedFile: { file: FileChange; source: DiffSource } | null;
  onSelectFile: (file: FileChange, source: DiffSource) => void;
  onCloseCommit: () => void;
  onRefresh: () => void;
  width?: number;
}

export function InspectorPanel({
  state,
  selectedHash,
  commitDetail,
  loadingCommitDetail,
  selectedFile,
  onSelectFile,
  onCloseCommit,
  onRefresh,
  width,
}: InspectorPanelProps) {
  const [fileFilter, setFileFilter] = useState('');
  const [copied, setCopied] = useState(false);
  const [layout, setLayout] = useState<'list' | 'tree'>(() => {
    return (localStorage.getItem('gitardo_inspector_layout') as 'list' | 'tree') || 'list';
  });

  const toggleLayout = (wanted: 'list' | 'tree') => {
    setLayout(wanted);
    localStorage.setItem('gitardo_inspector_layout', wanted);
  };

  const openMenu = useMenu();

  // Multi-selection state for Ctrl/Shift selective staging/discarding
  const [selectedUnstagedPaths, setSelectedUnstagedPaths] = useState<Set<string>>(new Set());
  const [selectedStagedPaths, setSelectedStagedPaths] = useState<Set<string>>(new Set());
  const [lastUnstagedIndex, setLastUnstagedIndex] = useState<number | null>(null);
  const [lastStagedIndex, setLastStagedIndex] = useState<number | null>(null);

  // Commit box state for WIP mode
  const [commitSummary, setCommitSummary] = useState('');
  const [commitDescription, setCommitDescription] = useState('');
  const [amend, setAmend] = useState(false);
  const [committing, setCommitting] = useState(false);

  const isWipMode = !selectedHash || selectedHash === 'WORKTREE';

  const copyHash = async (hash: string) => {
    await backend.copy(hash);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  const staged = state.working.staged;
  const unstaged = state.working.unstaged;
  const conflicts = state.working.conflicts;

  // Sync multi-selection sets when files change
  useEffect(() => {
    setSelectedUnstagedPaths((prev) => {
      const existing = new Set(unstaged.map((u) => u.path));
      const next = new Set<string>();
      for (const p of prev) {
        if (existing.has(p)) next.add(p);
      }
      return next;
    });
    setSelectedStagedPaths((prev) => {
      const existing = new Set(staged.map((s) => s.path));
      const next = new Set<string>();
      for (const p of prev) {
        if (existing.has(p)) next.add(p);
      }
      return next;
    });
  }, [unstaged, staged]);

  // Staging handlers
  const handleStageFile = async (file: FileChange, e?: React.MouseEvent) => {
    e?.stopPropagation();
    await backend.stage([file.path]);
    setSelectedUnstagedPaths((prev) => {
      const next = new Set(prev);
      next.delete(file.path);
      return next;
    });
    onRefresh();
  };

  const handleUnstageFile = async (file: FileChange, e?: React.MouseEvent) => {
    e?.stopPropagation();
    await backend.unstage([file.path]);
    setSelectedStagedPaths((prev) => {
      const next = new Set(prev);
      next.delete(file.path);
      return next;
    });
    onRefresh();
  };

  const handleDiscardFile = async (file: FileChange, e?: React.MouseEvent) => {
    e?.stopPropagation();
    if (confirm(`Discard changes to ${file.path}?`)) {
      await backend.discard([file.path]);
      setSelectedUnstagedPaths((prev) => {
        const next = new Set(prev);
        next.delete(file.path);
        return next;
      });
      onRefresh();
    }
  };

  const handleStageAll = async () => {
    await backend.stageAll();
    setSelectedUnstagedPaths(new Set());
    onRefresh();
  };

  const handleUnstageAll = async () => {
    await backend.unstageAll();
    setSelectedStagedPaths(new Set());
    onRefresh();
  };

  const handleDiscardAll = async () => {
    if (confirm('Discard all unstaged changes? This cannot be undone.')) {
      await backend.discardAll();
      setSelectedUnstagedPaths(new Set());
      onRefresh();
    }
  };

  // Selective Batch Actions
  const handleStageSelected = useCallback(async () => {
    const paths = Array.from(selectedUnstagedPaths);
    if (paths.length === 0) return;
    await backend.stage(paths);
    setSelectedUnstagedPaths(new Set());
    onRefresh();
  }, [selectedUnstagedPaths, onRefresh]);

  const handleDiscardSelected = useCallback(async () => {
    const paths = Array.from(selectedUnstagedPaths);
    if (paths.length === 0) return;
    if (confirm(`Discard changes to ${paths.length} file${paths.length > 1 ? 's' : ''}? This cannot be undone.`)) {
      await backend.discard(paths);
      setSelectedUnstagedPaths(new Set());
      onRefresh();
    }
  }, [selectedUnstagedPaths, onRefresh]);

  const handleUnstageSelected = useCallback(async () => {
    const paths = Array.from(selectedStagedPaths);
    if (paths.length === 0) return;
    await backend.unstage(paths);
    setSelectedStagedPaths(new Set());
    onRefresh();
  }, [selectedStagedPaths, onRefresh]);

  const handleStashSelected = useCallback(async (stagedOnly?: boolean) => {
    const paths = Array.from(stagedOnly ? selectedStagedPaths : selectedUnstagedPaths);
    if (paths.length === 0) return;
    const msg = window.prompt(
      `Enter stash message for ${paths.length} file${paths.length > 1 ? 's' : ''} (optional):`,
      `Selective stash (${paths.length} files)`
    );
    if (msg === null) return;
    try {
      await backend.stashPush(paths, stagedOnly, msg.trim() || undefined);
      if (stagedOnly) setSelectedStagedPaths(new Set());
      else setSelectedUnstagedPaths(new Set());
      onRefresh();
    } catch (err) {
      alert(`Stash failed: ${err}`);
    }
  }, [selectedStagedPaths, selectedUnstagedPaths, onRefresh]);

  // Click handlers with Ctrl/Shift multi-selection
  const handleUnstagedClick = (file: FileChange, index: number, e: React.MouseEvent) => {
    if (e.ctrlKey || e.metaKey) {
      setSelectedUnstagedPaths((prev) => {
        const next = new Set(prev);
        if (next.has(file.path)) {
          next.delete(file.path);
        } else {
          next.add(file.path);
        }
        return next;
      });
      setLastUnstagedIndex(index);
      setSelectedStagedPaths(new Set());
    } else if (e.shiftKey && lastUnstagedIndex !== null) {
      const start = Math.min(lastUnstagedIndex, index);
      const end = Math.max(lastUnstagedIndex, index);
      const next = new Set(selectedUnstagedPaths);
      for (let i = start; i <= end; i++) {
        if (unstaged[i]) next.add(unstaged[i].path);
      }
      setSelectedUnstagedPaths(next);
      setSelectedStagedPaths(new Set());
    } else {
      setSelectedUnstagedPaths(new Set([file.path]));
      setLastUnstagedIndex(index);
      setSelectedStagedPaths(new Set());
      onSelectFile(file, { kind: 'unstaged' });
    }
  };

  const handleStagedClick = (file: FileChange, index: number, e: React.MouseEvent) => {
    if (e.ctrlKey || e.metaKey) {
      setSelectedStagedPaths((prev) => {
        const next = new Set(prev);
        if (next.has(file.path)) {
          next.delete(file.path);
        } else {
          next.add(file.path);
        }
        return next;
      });
      setLastStagedIndex(index);
      setSelectedUnstagedPaths(new Set());
    } else if (e.shiftKey && lastStagedIndex !== null) {
      const start = Math.min(lastStagedIndex, index);
      const end = Math.max(lastStagedIndex, index);
      const next = new Set(selectedStagedPaths);
      for (let i = start; i <= end; i++) {
        if (staged[i]) next.add(staged[i].path);
      }
      setSelectedStagedPaths(next);
      setSelectedUnstagedPaths(new Set());
    } else {
      setSelectedStagedPaths(new Set([file.path]));
      setLastStagedIndex(index);
      setSelectedUnstagedPaths(new Set());
      onSelectFile(file, { kind: 'staged' });
    }
  };

  // Keyboard shortcuts (Space = stage/unstage, Delete/Backspace = discard)
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.isContentEditable)
      ) {
        return;
      }

      if (e.key === ' ' || e.code === 'Space') {
        if (selectedUnstagedPaths.size > 0) {
          e.preventDefault();
          handleStageSelected();
        } else if (selectedStagedPaths.size > 0) {
          e.preventDefault();
          handleUnstageSelected();
        }
      } else if (e.key === 'Delete' || e.key === 'Backspace') {
        if (selectedUnstagedPaths.size > 0) {
          e.preventDefault();
          handleDiscardSelected();
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [
    selectedUnstagedPaths,
    selectedStagedPaths,
    handleStageSelected,
    handleUnstageSelected,
    handleDiscardSelected,
  ]);

  const handleCommit = async () => {
    const fullMessage = commitDescription.trim()
      ? `${commitSummary.trim()}\n\n${commitDescription.trim()}`
      : commitSummary.trim();

    if (!amend && (!fullMessage || state.working.staged.length === 0)) {
      return;
    }

    try {
      setCommitting(true);
      await backend.commitChanges(fullMessage, amend);
      setCommitSummary('');
      setCommitDescription('');
      setAmend(false);
      onRefresh();
    } catch (err) {
      alert(`Commit failed: ${err}`);
    } finally {
      setCommitting(false);
    }
  };

  return (
    <aside
      className="inspector-panel"
      style={{
        width: width ?? 360,
        minWidth: 260,
        maxWidth: 800,
        background: 'var(--bg-secondary)',
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
        overflow: 'hidden',
      }}
    >
      {/* ===================== MODE 1: COMMIT DETAIL ===================== */}
      {!isWipMode && (
        <div style={{ display: 'flex', flexDirection: 'column', height: '100%', overflow: 'hidden' }}>
          {/* Header */}
          <div
            style={{
              padding: '12px 16px',
              borderBottom: '1px solid var(--border)',
              background: 'var(--bg-tertiary)',
              display: 'flex',
              flexDirection: 'column',
              gap: 8,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 8 }}>
              <div style={{ fontWeight: 600, fontSize: 'var(--font-size-base)', lineHeight: 1.3 }}>
                {loadingCommitDetail ? 'Loading commit...' : commitDetail?.subject || 'Commit Details'}
              </div>
              <button
                className="toolbar-btn icon-only"
                onClick={onCloseCommit}
                title="Close commit and view working changes"
                style={{ padding: 2 }}
              >
                <Icon name="close" size={13} />
              </button>
            </div>

            {commitDetail && (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 'var(--font-size-xs)', color: 'var(--text-muted)' }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <span>
                    <strong>{commitDetail.author}</strong> authored {relativeTime(commitDetail.date)}
                  </span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <button
                      className="toolbar-btn text-only"
                      onClick={async () => {
                        const newMsg = window.prompt('Reword commit message:', commitDetail.subject);
                        if (!newMsg || !newMsg.trim() || newMsg.trim() === commitDetail.subject) return;
                        try {
                          await backend.rewordCommit(selectedHash, newMsg.trim());
                          onRefresh();
                        } catch (err) {
                          alert(`Could not reword commit: ${err}`);
                        }
                      }}
                      style={{ fontSize: 'var(--font-size-xs)', gap: 4 }}
                      title="Reword this commit message"
                    >
                      <Icon name="edit" size={11} />
                      <span>Reword</span>
                    </button>
                    <button
                      className="toolbar-btn text-only"
                      onClick={() => copyHash(selectedHash)}
                      style={{ fontSize: 'var(--font-size-xs)', gap: 4 }}
                      title="Click to copy full commit hash"
                    >
                      <Icon name="copy" size={11} />
                      <span className="mono">{copied ? 'Copied' : shortHash(selectedHash)}</span>
                    </button>
                  </div>
                </div>
                <div>{fullDate(commitDetail.date)}</div>
                {commitDetail.parents.length > 1 && (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 4, flexWrap: 'wrap' }}>
                    <span className="count-badge" style={{ background: 'var(--accent)', color: '#fff', fontSize: 10, padding: '1px 6px' }}>
                      Merge Commit
                    </span>
                    <span>Parents: {commitDetail.parents.map((p) => shortHash(p)).join(' + ')}</span>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Commit Body (if present) */}
          {commitDetail?.body && (
            <div
              style={{
                padding: '8px 16px',
                borderBottom: '1px solid var(--border-subtle)',
                fontSize: 'var(--font-size-sm)',
                whiteSpace: 'pre-wrap',
                fontFamily: 'var(--font-mono)',
                maxHeight: 120,
                overflowY: 'auto',
                background: 'var(--bg-primary)',
              }}
            >
              {commitDetail.body}
            </div>
          )}

          {/* Files Header & Filter */}
          <div
            style={{
              padding: '8px 16px',
              borderBottom: '1px solid var(--border)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              background: 'var(--bg-secondary)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontWeight: 600, fontSize: 'var(--font-size-sm)' }}>
              <span>Files Changed</span>
              {commitDetail && <span className="count-badge">{commitDetail.files.length}</span>}
            </div>

            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              {/* Layout Toggle: Tree vs Flat List */}
              <div className="file-layout-toggle" title="Switch view between Tree and Flat list">
                <button
                  type="button"
                  className={`toolbar-btn icon-only ${layout === 'tree' ? 'active' : ''}`}
                  onClick={() => toggleLayout('tree')}
                  title="Tree View (hierarchical directory tree)"
                >
                  <Icon name="list-tree" size={13} />
                </button>
                <button
                  type="button"
                  className={`toolbar-btn icon-only ${layout === 'list' ? 'active' : ''}`}
                  onClick={() => toggleLayout('list')}
                  title="List View (flat list)"
                >
                  <Icon name="list-flat" size={13} />
                </button>
              </div>

              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  background: 'var(--bg-primary)',
                  border: '1px solid var(--border)',
                  borderRadius: 3,
                  padding: '2px 6px',
                  gap: 4,
                }}
              >
                <Icon name="search" size={11} />
                <input
                  type="text"
                  placeholder="Filter files..."
                  value={fileFilter}
                  onChange={(e) => setFileFilter(e.target.value)}
                  style={{
                    border: 'none',
                    background: 'transparent',
                    outline: 'none',
                    fontSize: 'var(--font-size-xs)',
                    width: 90,
                    color: 'var(--text-primary)',
                  }}
                />
              </div>
            </div>
          </div>

          {/* Changed Files List */}
          <div style={{ flex: 1, overflowY: 'auto' }}>
            {loadingCommitDetail ? (
              <div className="empty" style={{ padding: 24 }}>
                <Icon name="loading" spin size={20} />
                <div>Loading changes...</div>
              </div>
            ) : commitDetail ? (
              layout === 'tree' ? (
                <FileTreeView
                  files={commitDetail.files}
                  filterText={fileFilter}
                  selectedFilePath={selectedFile?.file.path}
                  onSelectFile={(file) =>
                    onSelectFile(file, {
                      kind: 'commit',
                      hash: selectedHash,
                      parent: commitDetail.parents?.[0] || null,
                    })
                  }
                />
              ) : (
                commitDetail.files
                  .filter((f) => f.path.toLowerCase().includes(fileFilter.toLowerCase()))
                  .map((file) => {
                    const isSelected = selectedFile?.file.path === file.path;
                    return (
                      <div
                        key={file.path}
                        onClick={() =>
                          onSelectFile(file, {
                            kind: 'commit',
                            hash: selectedHash,
                            parent: commitDetail.parents?.[0] || null,
                          })
                        }
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          padding: '6px 16px',
                          borderBottom: '1px solid var(--border-subtle)',
                          fontSize: 'var(--font-size-sm)',
                          cursor: 'pointer',
                          background: isSelected ? 'var(--bg-selected)' : undefined,
                          color: isSelected ? '#ffffff' : undefined,
                        }}
                        title={`Click to view diff for ${file.path}`}
                      >
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, overflow: 'hidden' }}>
                          <span
                            className="mono"
                            style={{
                              fontWeight: 700,
                              width: 14,
                              color:
                                file.status === 'A'
                                  ? 'var(--success)'
                                  : file.status === 'D'
                                  ? 'var(--danger)'
                                  : 'var(--warning)',
                            }}
                          >
                            {file.status}
                          </span>
                          <span className="mono" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                            {file.path}
                          </span>
                        </div>
                      </div>
                    );
                  })
              )
            ) : (
              <div className="empty" style={{ padding: 20 }}>
                No commit selected.
              </div>
            )}
          </div>
        </div>
      )}

      {/* ===================== MODE 2: WIP / STAGING & COMMIT ZONE ===================== */}
      {isWipMode && (
        <div style={{ display: 'flex', flexDirection: 'column', height: '100%', overflow: 'hidden' }}>
          {/* Header */}
          <div
            style={{
              padding: '10px 16px',
              borderBottom: '1px solid var(--border)',
              background: 'var(--bg-tertiary)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <Icon name="git-pull-request" size={15} />
              <span style={{ fontWeight: 600, fontSize: 'var(--font-size-sm)' }}>
                Working Tree Changes
              </span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              {/* Layout Toggle: Tree vs Flat List */}
              <div className="file-layout-toggle" title="Switch view between Tree and Flat list">
                <button
                  type="button"
                  className={`toolbar-btn icon-only ${layout === 'tree' ? 'active' : ''}`}
                  onClick={() => toggleLayout('tree')}
                  title="Tree View (hierarchical directory tree)"
                >
                  <Icon name="list-tree" size={13} />
                </button>
                <button
                  type="button"
                  className={`toolbar-btn icon-only ${layout === 'list' ? 'active' : ''}`}
                  onClick={() => toggleLayout('list')}
                  title="List View (flat list)"
                >
                  <Icon name="list-flat" size={13} />
                </button>
              </div>

              <span
                className="count-badge"
                style={{
                  background: state.changes > 0 ? 'var(--accent)' : 'var(--bg-secondary)',
                  color: state.changes > 0 ? '#fff' : 'var(--text-muted)',
                }}
              >
                {state.changes}
              </span>
            </div>
          </div>

          {/* Staging Area Scroller */}
          <div style={{ flex: 1, overflowY: 'auto', display: 'flex', flexDirection: 'column' }}>
            {/* Merge Conflicts (if any) */}
            {conflicts.length > 0 && (
              <div className="changes-group" style={{ borderBottom: '1px solid var(--border)' }}>
                <div
                  style={{
                    padding: '6px 16px',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    background: 'rgba(248, 81, 73, 0.1)',
                    fontWeight: 600,
                    fontSize: 'var(--font-size-xs)',
                  }}
                >
                  <span style={{ color: 'var(--danger)' }}>Merge Conflicts ({conflicts.length})</span>
                </div>
                {conflicts.map((c) => (
                  <div
                    key={c.path}
                    onClick={() => onSelectFile({ path: c.path, status: 'U' }, { kind: 'conflict' })}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      padding: '5px 16px',
                      fontSize: 'var(--font-size-sm)',
                      cursor: 'pointer',
                      gap: 8,
                      background: selectedFile?.file.path === c.path ? 'var(--bg-selected)' : undefined,
                      color: selectedFile?.file.path === c.path ? '#fff' : undefined,
                    }}
                  >
                    <span className="mono" style={{ color: 'var(--danger)', fontWeight: 700 }}>!</span>
                    <span className="mono" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      {c.path}
                    </span>
                  </div>
                ))}
              </div>
            )}

            {/* Staged Changes Section */}
            <div style={{ borderBottom: '1px solid var(--border)' }}>
              <div
                style={{
                  padding: '6px 16px',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  background: 'var(--bg-tertiary)',
                  fontSize: 'var(--font-size-xs)',
                  fontWeight: 600,
                }}
              >
                <span>Staged Changes ({staged.length})</span>
                {selectedStagedPaths.size > 1 ? (
                  <div style={{ display: 'flex', gap: 6 }}>
                    <button
                      className="toolbar-btn"
                      onClick={handleUnstageSelected}
                      style={{ fontSize: 'var(--font-size-xs)', padding: '1px 8px', height: 22 }}
                      title="Unstage selected files (Space)"
                    >
                      <Icon name="dash" size={10} />
                      <span>Unstage ({selectedStagedPaths.size})</span>
                    </button>
                    <button
                      className="toolbar-btn text-only"
                      onClick={() => handleStashSelected(true)}
                      style={{ fontSize: 'var(--font-size-xs)', padding: '1px 6px', height: 22, color: 'var(--accent)' }}
                      title="Stash selected staged files"
                    >
                      <Icon name="git-stash" size={10} />
                      <span>Stash ({selectedStagedPaths.size})</span>
                    </button>
                  </div>
                ) : (
                  staged.length > 0 && (
                    <div style={{ display: 'flex', gap: 8 }}>
                      <button
                        className="toolbar-btn text-only"
                        onClick={handleUnstageAll}
                        style={{ fontSize: 'var(--font-size-xs)', padding: '0 4px' }}
                        title="Unstage all files"
                      >
                        Unstage All
                      </button>
                      <button
                        className="toolbar-btn text-only"
                        onClick={async () => {
                          const msg = window.prompt('Stash message for all staged changes (optional):');
                          if (msg === null) return;
                          await backend.stashPush(undefined, true, msg.trim() || undefined);
                          onRefresh();
                        }}
                        style={{ fontSize: 'var(--font-size-xs)', padding: '0 4px', color: 'var(--accent)' }}
                        title="Stash all staged files"
                      >
                        Stash Staged
                      </button>
                    </div>
                  )
                )}
              </div>

              {layout === 'tree' ? (
                <FileTreeView
                  files={staged}
                  selectedFilePath={selectedFile?.source.kind === 'staged' ? selectedFile.file.path : undefined}
                  onSelectFile={(f) => onSelectFile(f, { kind: 'staged' })}
                  onContextMenu={(e, f) => {
                    e.stopPropagation();
                    openMenu(e, [
                      {
                        label: 'Unstage File',
                        run: async () => {
                          await backend.unstage([f.path]);
                          onRefresh();
                        },
                      },
                      {
                        label: 'Copy Path',
                        run: () => {
                          backend.copy(f.path);
                        },
                      },
                    ]);
                  }}
                  renderActions={(f) => (
                    <button
                      className="row-btn icon-only"
                      onClick={async (e) => {
                        e.stopPropagation();
                        await backend.unstage([f.path]);
                        onRefresh();
                      }}
                      title="Unstage file"
                      style={{ height: 20, width: 20, padding: 0 }}
                    >
                      <Icon name="dash" size={11} />
                    </button>
                  )}
                />
              ) : (
                staged.map((f, idx) => {
                  const isSelected = selectedFile?.file.path === f.path && selectedFile?.source.kind === 'staged';
                  const isMultiSelected = selectedStagedPaths.has(f.path);
                  return (
                    <div
                      key={f.path}
                      onClick={(e) => handleStagedClick(f, idx, e)}
                      onContextMenu={(e) => {
                        e.stopPropagation();
                        const isTargetInMulti = selectedStagedPaths.has(f.path) && selectedStagedPaths.size > 1;
                        const pathsToActOn = isTargetInMulti ? Array.from(selectedStagedPaths) : [f.path];
                        openMenu(e, [
                          {
                            label: isTargetInMulti ? `Unstage ${pathsToActOn.length} Selected Files` : 'Unstage File',
                            run: async () => {
                              await backend.unstage(pathsToActOn);
                              setSelectedStagedPaths(new Set());
                              onRefresh();
                            },
                          },
                          {
                            label: isTargetInMulti ? `Stash ${pathsToActOn.length} Selected Files…` : 'Stash Selected File…',
                            run: async () => {
                              const msg = window.prompt(`Stash message for ${pathsToActOn.length} staged file(s) (optional):`);
                              if (msg === null) return;
                              await backend.stashPush(pathsToActOn, true, msg.trim() || undefined);
                              setSelectedStagedPaths(new Set());
                              onRefresh();
                            },
                          },
                          {
                            label: 'Copy Path',
                            run: () => {
                              backend.copy(pathsToActOn.join('\n'));
                            },
                          },
                        ]);
                      }}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        padding: '5px 16px',
                        fontSize: 'var(--font-size-sm)',
                        cursor: 'pointer',
                        userSelect: 'none',
                        background: isSelected
                          ? 'var(--bg-selected)'
                          : isMultiSelected
                          ? 'rgba(56, 139, 253, 0.25)'
                          : undefined,
                        color: isSelected ? '#ffffff' : undefined,
                      }}
                      title="Click to view diff | Ctrl+Click to multi-select | Space to unstage"
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, overflow: 'hidden' }}>
                        <span
                          className="mono"
                          style={{
                            fontWeight: 700,
                            width: 14,
                            color:
                              f.status === 'A'
                                ? 'var(--success)'
                                : f.status === 'D'
                                ? 'var(--danger)'
                                : 'var(--warning)',
                          }}
                        >
                          {f.status}
                        </span>
                        <span className="mono" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {f.path}
                        </span>
                      </div>

                      <button
                        className="row-btn icon-only"
                        onClick={(e) => handleUnstageFile(f, e)}
                        title="Unstage file"
                        style={{ height: 20, width: 20, padding: 0 }}
                      >
                        <Icon name="dash" size={11} />
                      </button>
                    </div>
                  );
                })
              )}
            </div>

            {/* Unstaged Changes Section */}
            <div>
              <div
                style={{
                  padding: '6px 16px',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  background: 'var(--bg-tertiary)',
                  fontSize: 'var(--font-size-xs)',
                  fontWeight: 600,
                }}
              >
                <span>Unstaged Files ({unstaged.length})</span>
                {selectedUnstagedPaths.size > 1 ? (
                  <div style={{ display: 'flex', gap: 6 }}>
                    <button
                      className="toolbar-btn primary"
                      onClick={handleStageSelected}
                      style={{ fontSize: 'var(--font-size-xs)', padding: '2px 8px', height: 22 }}
                      title="Stage selected files (Space)"
                    >
                      <Icon name="add" size={10} />
                      <span>Stage ({selectedUnstagedPaths.size})</span>
                    </button>
                    <button
                      className="toolbar-btn text-only"
                      onClick={() => handleStashSelected(false)}
                      style={{ fontSize: 'var(--font-size-xs)', padding: '2px 6px', height: 22, color: 'var(--accent)' }}
                      title="Stash selected files"
                    >
                      <Icon name="git-stash" size={10} />
                      <span>Stash ({selectedUnstagedPaths.size})</span>
                    </button>
                    <button
                      className="toolbar-btn text-only"
                      onClick={handleDiscardSelected}
                      style={{ fontSize: 'var(--font-size-xs)', padding: '2px 6px', height: 22, color: 'var(--danger)' }}
                      title="Discard selected files (Delete)"
                    >
                      <span>Discard ({selectedUnstagedPaths.size})</span>
                    </button>
                  </div>
                ) : (
                  unstaged.length > 0 && (
                    <div style={{ display: 'flex', gap: 8 }}>
                      <button
                        className="toolbar-btn text-only"
                        onClick={handleStageAll}
                        style={{ fontSize: 'var(--font-size-xs)', padding: '0 4px' }}
                        title="Stage all files"
                      >
                        Stage All
                      </button>
                      <button
                        className="toolbar-btn text-only"
                        onClick={async () => {
                          const msg = window.prompt('Stash message for all unstaged changes (optional):');
                          if (msg === null) return;
                          await backend.stashPush(undefined, false, msg.trim() || undefined);
                          onRefresh();
                        }}
                        style={{ fontSize: 'var(--font-size-xs)', padding: '0 4px', color: 'var(--accent)' }}
                        title="Stash all unstaged files"
                      >
                        Stash All
                      </button>
                      <button
                        className="toolbar-btn text-only"
                        onClick={handleDiscardAll}
                        style={{ fontSize: 'var(--font-size-xs)', padding: '0 4px', color: 'var(--danger)' }}
                        title="Discard all changes"
                      >
                        Discard All
                      </button>
                    </div>
                  )
                )}
              </div>

              {layout === 'tree' ? (
                <FileTreeView
                  files={unstaged}
                  selectedFilePath={selectedFile?.source.kind === 'unstaged' ? selectedFile.file.path : undefined}
                  onSelectFile={(f) => onSelectFile(f, { kind: 'unstaged' })}
                  onContextMenu={(e, f) => {
                    e.stopPropagation();
                    openMenu(e, [
                      {
                        label: 'Stage File',
                        run: async () => {
                          await backend.stage([f.path]);
                          onRefresh();
                        },
                      },
                      {
                        label: 'Discard Changes…',
                        danger: true,
                        run: async () => {
                          if (confirm(`Discard changes in ${f.path}?`)) {
                            await backend.discard([f.path]);
                            onRefresh();
                          }
                        },
                      },
                      {
                        label: 'Copy Path',
                        run: () => {
                          backend.copy(f.path);
                        },
                      },
                    ]);
                  }}
                  renderActions={(f) => (
                    <div style={{ display: 'flex', gap: 4 }}>
                      <button
                        className="row-btn icon-only"
                        onClick={(e) => handleStageFile(f, e)}
                        title="Stage file"
                        style={{ height: 20, width: 20, padding: 0 }}
                      >
                        <Icon name="add" size={11} />
                      </button>
                      {f.status !== '?' && (
                        <button
                          className="row-btn icon-only"
                          onClick={(e) => handleDiscardFile(f, e)}
                          title="Discard changes"
                          style={{ height: 20, width: 20, padding: 0 }}
                        >
                          <Icon name="close" size={11} />
                        </button>
                      )}
                    </div>
                  )}
                />
              ) : (
                unstaged.map((f, idx) => {
                  const isSelected = selectedFile?.file.path === f.path && selectedFile?.source.kind === 'unstaged';
                  const isMultiSelected = selectedUnstagedPaths.has(f.path);
                  return (
                    <div
                      key={f.path}
                      onClick={(e) => handleUnstagedClick(f, idx, e)}
                      onContextMenu={(e) => {
                        e.stopPropagation();
                        const isTargetInMulti = selectedUnstagedPaths.has(f.path) && selectedUnstagedPaths.size > 1;
                        const pathsToActOn = isTargetInMulti ? Array.from(selectedUnstagedPaths) : [f.path];
                        openMenu(e, [
                          {
                            label: isTargetInMulti ? `Stage ${pathsToActOn.length} Selected Files` : 'Stage File',
                            run: async () => {
                              await backend.stage(pathsToActOn);
                              setSelectedUnstagedPaths(new Set());
                              onRefresh();
                            },
                          },
                          {
                            label: isTargetInMulti ? `Stash ${pathsToActOn.length} Selected Files…` : 'Stash Selected File…',
                            run: async () => {
                              const msg = window.prompt(`Stash message for ${pathsToActOn.length} file(s) (optional):`);
                              if (msg === null) return;
                              await backend.stashPush(pathsToActOn, false, msg.trim() || undefined);
                              setSelectedUnstagedPaths(new Set());
                              onRefresh();
                            },
                          },
                          {
                            label: isTargetInMulti ? `Discard ${pathsToActOn.length} Selected Files...` : 'Discard Changes...',
                            run: async () => {
                              if (confirm(`Discard changes to ${pathsToActOn.length} file${pathsToActOn.length > 1 ? 's' : ''}?`)) {
                                await backend.discard(pathsToActOn);
                                setSelectedUnstagedPaths(new Set());
                                onRefresh();
                              }
                            },
                          },
                          {
                            label: 'Copy Path',
                            run: () => {
                              backend.copy(pathsToActOn.join('\n'));
                            },
                          },
                        ]);
                      }}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        padding: '5px 16px',
                        fontSize: 'var(--font-size-sm)',
                        cursor: 'pointer',
                        userSelect: 'none',
                        background: isSelected
                          ? 'var(--bg-selected)'
                          : isMultiSelected
                          ? 'rgba(56, 139, 253, 0.25)'
                          : undefined,
                        color: isSelected ? '#ffffff' : undefined,
                      }}
                      title="Click to view diff | Ctrl+Click to multi-select | Space to stage | Del to discard"
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, overflow: 'hidden' }}>
                        <span
                          className="mono"
                          style={{
                            fontWeight: 700,
                            width: 14,
                            color:
                              f.status === '?'
                                ? 'var(--info)'
                                : f.status === 'D'
                                ? 'var(--danger)'
                                : 'var(--warning)',
                          }}
                        >
                          {f.status}
                        </span>
                        <span className="mono" style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {f.path}
                        </span>
                      </div>

                      <div style={{ display: 'flex', gap: 4 }}>
                        <button
                          className="row-btn icon-only"
                          onClick={(e) => handleStageFile(f, e)}
                          title="Stage file"
                          style={{ height: 20, width: 20, padding: 0 }}
                        >
                          <Icon name="add" size={11} />
                        </button>
                        {f.status !== '?' && (
                          <button
                            className="row-btn icon-only"
                            onClick={(e) => handleDiscardFile(f, e)}
                            title="Discard changes"
                            style={{ height: 20, width: 20, padding: 0 }}
                          >
                            <Icon name="close" size={11} />
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })
              )}
            </div>
          </div>

          {/* Bottom Commit Box (GitKraken Commit Zone) */}
          <div
            style={{
              padding: 12,
              borderTop: '1px solid var(--border)',
              background: 'var(--bg-primary)',
              display: 'flex',
              flexDirection: 'column',
              gap: 8,
            }}
          >
            <input
              type="text"
              placeholder="Commit summary..."
              value={commitSummary}
              onChange={(e) => setCommitSummary(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
                  handleCommit();
                }
              }}
              style={{
                padding: '6px 10px',
                fontSize: 'var(--font-size-sm)',
                borderRadius: 4,
                border: '1px solid var(--border)',
                background: 'var(--bg-secondary)',
                color: 'var(--text-primary)',
              }}
            />

            <textarea
              placeholder="Description (optional)..."
              value={commitDescription}
              rows={3}
              onChange={(e) => setCommitDescription(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
                  handleCommit();
                }
              }}
              style={{
                padding: '6px 10px',
                fontSize: 'var(--font-size-sm)',
                borderRadius: 4,
                border: '1px solid var(--border)',
                background: 'var(--bg-secondary)',
                color: 'var(--text-primary)',
                resize: 'none',
              }}
            />

            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 'var(--font-size-xs)', cursor: 'pointer' }}>
                <input
                  type="checkbox"
                  checked={amend}
                  disabled={!state.head}
                  onChange={(e) => setAmend(e.target.checked)}
                />
                <span>Amend previous commit</span>
              </label>

              <button
                className="toolbar-btn primary"
                disabled={committing || (!amend && (!commitSummary.trim() || staged.length === 0))}
                onClick={handleCommit}
                style={{ padding: '6px 14px', fontWeight: 600, fontSize: 'var(--font-size-sm)' }}
                title="Commit staged changes (Ctrl+Enter)"
              >
                <Icon name="check" size={13} />
                <span>{amend ? 'Amend' : `Commit (${staged.length})`}</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </aside>
  );
}

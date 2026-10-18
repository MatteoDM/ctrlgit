import { useCallback, useEffect, useState } from 'react';
import type { DiffSource, FileChange, FileHunks, Hunk, RepoState } from '../../shared/protocol';
import { backend } from '../../tauri-bridge';
import { Icon } from '../Shared/Icon';
import { DiffViewer } from '../Diff/DiffViewer';
import { useMenu } from '../Shared/ContextMenu';

interface ChangesViewProps {
  state: RepoState;
  onRefresh: () => void;
  onOpenCommitDetail?: (hash: string) => void;
}

export function ChangesView({ state, onRefresh, onOpenCommitDetail }: ChangesViewProps) {
  const openMenu = useMenu();
  const [selectedFile, setSelectedFile] = useState<{
    file: FileChange;
    source: DiffSource;
  } | null>(null);
  const [diffText, setDiffText] = useState<string>('');
  const [loadingDiff, setLoadingDiff] = useState<boolean>(false);

  // Multi-selection states for Ctrl/Shift click
  const [selectedStagedPaths, setSelectedStagedPaths] = useState<Set<string>>(new Set());
  const [selectedUnstagedPaths, setSelectedUnstagedPaths] = useState<Set<string>>(new Set());
  const [selectedUntrackedPaths, setSelectedUntrackedPaths] = useState<Set<string>>(new Set());

  const [lastStagedIndex, setLastStagedIndex] = useState<number | null>(null);
  const [lastUnstagedIndex, setLastUnstagedIndex] = useState<number | null>(null);
  const [lastUntrackedIndex, setLastUntrackedIndex] = useState<number | null>(null);

  // Unfolded hunks keyed by "staged:path" or "unstaged:path"
  const [openHunks, setOpenHunks] = useState<Record<string, FileHunks | null>>({});

  // Commit box state
  const [commitMessage, setCommitMessage] = useState<string>('');
  const [amend, setAmend] = useState<boolean>(false);
  const [committing, setCommitting] = useState<boolean>(false);

  const { working } = state;
  const staged = working.staged;
  const unstaged = working.unstaged.filter((f) => f.status !== '?');
  const untracked = working.unstaged.filter((f) => f.status === '?');
  const conflicts = working.conflicts;

  const totalChanges = staged.length + unstaged.length + untracked.length + conflicts.length;

  // Load diff when selectedFile changes
  useEffect(() => {
    if (!selectedFile) {
      setDiffText('');
      return;
    }
    let active = true;
    setLoadingDiff(true);

    backend
      .getFileDiff(selectedFile.source, selectedFile.file)
      .then((diff: string) => {
        if (active) {
          setDiffText(diff);
          setLoadingDiff(false);
        }
      })
      .catch((err: unknown) => {
        console.error('Failed to get diff:', err);
        if (active) {
          setDiffText(`Error loading diff: ${err}`);
          setLoadingDiff(false);
        }
      });

    return () => {
      active = false;
    };
  }, [selectedFile]);

  // Stage / Unstage / Discard file handlers
  const handleStageFile = async (file: FileChange, e?: React.MouseEvent) => {
    e?.stopPropagation();
    await backend.stage([file.path]);
    onRefresh();
  };

  const handleUnstageFile = async (file: FileChange, e?: React.MouseEvent) => {
    e?.stopPropagation();
    await backend.unstage([file.path]);
    onRefresh();
  };

  const handleDiscardFile = async (file: FileChange, e?: React.MouseEvent) => {
    e?.stopPropagation();
    if (confirm(`Are you sure you want to discard changes in ${file.path}?`)) {
      await backend.discard([file.path]);
      if (selectedFile?.file.path === file.path) {
        setSelectedFile(null);
      }
      onRefresh();
    }
  };

  const handleStageAll = async () => {
    await backend.stageAll();
    onRefresh();
  };

  const handleUnstageAll = async () => {
    await backend.unstageAll();
    onRefresh();
  };

  const handleDiscardAll = async () => {
    if (confirm('Are you sure you want to discard all uncommitted changes? This cannot be undone.')) {
      await backend.discardAll();
      setSelectedFile(null);
      setSelectedStagedPaths(new Set());
      setSelectedUnstagedPaths(new Set());
      setSelectedUntrackedPaths(new Set());
      onRefresh();
    }
  };

  // Selective Batch Actions
  const handleStageSelected = useCallback(async (isUntracked = false) => {
    const paths = Array.from(isUntracked ? selectedUntrackedPaths : selectedUnstagedPaths);
    if (paths.length === 0) return;
    await backend.stage(paths);
    if (isUntracked) setSelectedUntrackedPaths(new Set());
    else setSelectedUnstagedPaths(new Set());
    onRefresh();
  }, [selectedUnstagedPaths, selectedUntrackedPaths, onRefresh]);

  const handleUnstageSelected = useCallback(async () => {
    const paths = Array.from(selectedStagedPaths);
    if (paths.length === 0) return;
    await backend.unstage(paths);
    setSelectedStagedPaths(new Set());
    onRefresh();
  }, [selectedStagedPaths, onRefresh]);

  const handleDiscardSelected = useCallback(async (isUntracked = false) => {
    const paths = Array.from(isUntracked ? selectedUntrackedPaths : selectedUnstagedPaths);
    if (paths.length === 0) return;
    if (confirm(`Discard changes to ${paths.length} file${paths.length > 1 ? 's' : ''}? This cannot be undone.`)) {
      await backend.discard(paths);
      if (selectedFile && paths.includes(selectedFile.file.path)) {
        setSelectedFile(null);
      }
      if (isUntracked) setSelectedUntrackedPaths(new Set());
      else setSelectedUnstagedPaths(new Set());
      onRefresh();
    }
  }, [selectedUnstagedPaths, selectedUntrackedPaths, selectedFile, onRefresh]);

  const handleStashSelected = useCallback(async (stagedOnly = false) => {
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
  const handleStagedClick = (file: FileChange, index: number, e: React.MouseEvent) => {
    if (e.ctrlKey || e.metaKey) {
      setSelectedStagedPaths((prev) => {
        const next = new Set(prev);
        if (next.has(file.path)) next.delete(file.path);
        else next.add(file.path);
        return next;
      });
      setLastStagedIndex(index);
    } else if (e.shiftKey && lastStagedIndex !== null) {
      const start = Math.min(lastStagedIndex, index);
      const end = Math.max(lastStagedIndex, index);
      const next = new Set(selectedStagedPaths);
      for (let i = start; i <= end; i++) {
        if (staged[i]) next.add(staged[i].path);
      }
      setSelectedStagedPaths(next);
    } else {
      setSelectedStagedPaths(new Set([file.path]));
      setLastStagedIndex(index);
      setSelectedFile({ file, source: { kind: 'staged' } });
    }
  };

  const handleUnstagedClick = (file: FileChange, index: number, e: React.MouseEvent) => {
    if (e.ctrlKey || e.metaKey) {
      setSelectedUnstagedPaths((prev) => {
        const next = new Set(prev);
        if (next.has(file.path)) next.delete(file.path);
        else next.add(file.path);
        return next;
      });
      setLastUnstagedIndex(index);
    } else if (e.shiftKey && lastUnstagedIndex !== null) {
      const start = Math.min(lastUnstagedIndex, index);
      const end = Math.max(lastUnstagedIndex, index);
      const next = new Set(selectedUnstagedPaths);
      for (let i = start; i <= end; i++) {
        if (unstaged[i]) next.add(unstaged[i].path);
      }
      setSelectedUnstagedPaths(next);
    } else {
      setSelectedUnstagedPaths(new Set([file.path]));
      setLastUnstagedIndex(index);
      setSelectedFile({ file, source: { kind: 'unstaged' } });
    }
  };

  const handleUntrackedClick = (file: FileChange, index: number, e: React.MouseEvent) => {
    if (e.ctrlKey || e.metaKey) {
      setSelectedUntrackedPaths((prev) => {
        const next = new Set(prev);
        if (next.has(file.path)) next.delete(file.path);
        else next.add(file.path);
        return next;
      });
      setLastUntrackedIndex(index);
    } else if (e.shiftKey && lastUntrackedIndex !== null) {
      const start = Math.min(lastUntrackedIndex, index);
      const end = Math.max(lastUntrackedIndex, index);
      const next = new Set(selectedUntrackedPaths);
      for (let i = start; i <= end; i++) {
        if (untracked[i]) next.add(untracked[i].path);
      }
      setSelectedUntrackedPaths(next);
    } else {
      setSelectedUntrackedPaths(new Set([file.path]));
      setLastUntrackedIndex(index);
      setSelectedFile({ file, source: { kind: 'unstaged' } });
    }
  };

  // Toggle unfolding file into hunks
  const toggleHunks = async (file: FileChange, isStaged: boolean, e: React.MouseEvent) => {
    e.stopPropagation();
    const key = `${isStaged ? 'staged' : 'unstaged'}:${file.path}`;
    if (key in openHunks) {
      const next = { ...openHunks };
      delete next[key];
      setOpenHunks(next);
    } else {
      setOpenHunks((prev) => ({ ...prev, [key]: null }));
      const hunks = await backend.getHunks(file.path, isStaged);
      setOpenHunks((prev) => ({ ...prev, [key]: hunks }));
    }
  };

  // Hunk operations
  const makePatchFromHunk = (file: FileChange, hunk: Hunk) => {
    return `--- a/${file.path}\n+++ b/${file.path}\n${hunk.header}\n${hunk.lines.join('\n')}\n`;
  };

  const handleStageHunk = async (file: FileChange, hunk: Hunk) => {
    const patch = makePatchFromHunk(file, hunk);
    await backend.stageHunk(file.path, patch);
    onRefresh();
  };

  const handleUnstageHunk = async (file: FileChange, hunk: Hunk) => {
    const patch = makePatchFromHunk(file, hunk);
    await backend.unstageHunk(file.path, patch);
    onRefresh();
  };

  const handleDiscardHunk = async (file: FileChange, hunk: Hunk) => {
    const patch = makePatchFromHunk(file, hunk);
    await backend.discardHunk(file.path, patch);
    onRefresh();
  };

  // Commit handler
  const handleCommit = async () => {
    if (!amend && (!commitMessage.trim() || staged.length === 0)) {
      return;
    }
    try {
      setCommitting(true);
      await backend.commitChanges(commitMessage.trim(), amend);
      setCommitMessage('');
      setAmend(false);
      setSelectedFile(null);
      onRefresh();
    } catch (err) {
      alert(`Commit failed: ${err}`);
    } finally {
      setCommitting(false);
    }
  };

  return (
    <div className="changes-layout">
      {/* Left panel: File lists & Commit Box */}
      <div className="changes-sidebar">
        {/* Global Toolbar */}
        <div className="changes-toolbar">
          <div className="title">
            <Icon name="git-pull-request" size={15} />
            <strong>Uncommitted Changes</strong>
            <span className="count-badge">{totalChanges}</span>
          </div>

          <div className="actions">
            {unstaged.length + untracked.length > 0 && (
              <button
                className="toolbar-btn"
                onClick={handleStageAll}
                title="Stage all changes"
              >
                <Icon name="add" size={12} />
                <span>Stage All</span>
              </button>
            )}
            {staged.length > 0 && (
              <button
                className="toolbar-btn"
                onClick={handleUnstageAll}
                title="Unstage all changes"
              >
                <Icon name="dash" size={12} />
                <span>Unstage All</span>
              </button>
            )}
            {totalChanges > 0 && (
              <button
                className="toolbar-btn danger"
                onClick={handleDiscardAll}
                title="Discard all changes"
              >
                <Icon name="close" size={12} />
                <span>Discard All</span>
              </button>
            )}
          </div>
        </div>

        {/* Scrollable File Lists */}
        <div className="changes-lists-scroll">
          {totalChanges === 0 && (
            <div className="empty" style={{ padding: '40px 16px' }}>
              <Icon name="check" size={32} />
              <div style={{ fontWeight: 600, marginTop: 8 }}>Working tree clean</div>
              <p className="muted" style={{ margin: '4px 0 0 0', fontSize: 'var(--font-size-sm)' }}>
                No modified, staged, or untracked files.
              </p>
            </div>
          )}

          {/* 1. Merge Conflicts */}
          {conflicts.length > 0 && (
            <div className="changes-group">
              <div className="changes-group-header conflict-header">
                <span className="grow">Merge Conflicts</span>
                <span className="count-badge danger">{conflicts.length}</span>
              </div>
              {conflicts.map((c) => (
                <div
                  key={c.path}
                  className={`change-file-row ${selectedFile?.file.path === c.path ? 'selected' : ''}`}
                  onClick={() => setSelectedFile({ file: { path: c.path, status: 'U' }, source: { kind: 'conflict' } })}
                >
                  <span className="status-pill status-U">U</span>
                  <span className="file-path mono grow">{c.path}</span>
                  <button
                    className="row-btn primary"
                    onClick={(e) => {
                      e.stopPropagation();
                      backend.stage([c.path]).then(onRefresh);
                    }}
                    title="Mark resolved (stage)"
                  >
                    Resolve
                  </button>
                </div>
              ))}
            </div>
          )}

          {/* 2. Staged Changes */}
          {staged.length > 0 && (
            <div className="changes-group">
              <div className="changes-group-header">
                <span className="grow">Staged Changes</span>
                <span className="count-badge">{staged.length}</span>
                {selectedStagedPaths.size > 1 ? (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <button
                      className="toolbar-btn"
                      onClick={handleUnstageSelected}
                      style={{ fontSize: 'var(--font-size-xs)', height: 20, padding: '1px 6px' }}
                      title="Unstage selected files"
                    >
                      <Icon name="dash" size={10} />
                      <span>Unstage ({selectedStagedPaths.size})</span>
                    </button>
                    <button
                      className="toolbar-btn text-only"
                      onClick={() => handleStashSelected(true)}
                      style={{ fontSize: 'var(--font-size-xs)', height: 20, padding: '1px 6px', color: 'var(--accent)' }}
                      title="Stash selected staged files"
                    >
                      <Icon name="git-stash" size={10} />
                      <span>Stash ({selectedStagedPaths.size})</span>
                    </button>
                  </div>
                ) : (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <button
                      className="row-btn"
                      onClick={() => handleStashSelected(true)}
                      title="Stash staged changes"
                      style={{ fontSize: 'var(--font-size-xs)', padding: '0 4px', display: 'flex', alignItems: 'center', gap: 2 }}
                    >
                      <Icon name="git-stash" size={11} />
                      <span>Stash</span>
                    </button>
                    <button
                      className="row-btn icon-only"
                      onClick={handleUnstageAll}
                      title="Unstage all"
                    >
                      <Icon name="dash" size={12} />
                    </button>
                  </div>
                )}
              </div>

              {staged.map((f, idx) => {
                const isSelected = selectedFile?.file.path === f.path && selectedFile.source.kind === 'staged';
                const isMultiSelected = selectedStagedPaths.has(f.path);
                const key = `staged:${f.path}`;
                const isFolded = key in openHunks;
                const hunks = openHunks[key];

                return (
                  <div key={`staged-${f.path}`} className="change-item-block">
                    <div
                      className={`change-file-row ${isSelected ? 'selected' : ''}`}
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
                            run: () => backend.copy(pathsToActOn.join('\n')),
                          },
                        ]);
                      }}
                      style={{
                        background: isSelected
                          ? 'var(--bg-selected)'
                          : isMultiSelected
                          ? 'rgba(56, 139, 253, 0.25)'
                          : undefined,
                      }}
                    >
                      <span
                        className="fold-icon"
                        onClick={(e) => toggleHunks(f, true, e)}
                        title={isFolded ? 'Fold hunks' : 'Unfold hunks'}
                      >
                        <Icon name={isFolded ? 'chevron-down' : 'chevron-right'} size={11} />
                      </span>
                      <span className={`status-pill status-${f.status}`}>{f.status}</span>
                      <span className="file-path mono grow" title={f.path}>
                        {f.path}
                      </span>
                      <div className="row-actions">
                        <button
                          className="row-btn"
                          onClick={(e) => handleUnstageFile(f, e)}
                          title="Unstage this file"
                        >
                          <Icon name="dash" size={12} />
                        </button>
                      </div>
                    </div>

                    {/* Unfolded Hunk List */}
                    {isFolded && (
                      <div className="unfolded-hunks mono">
                        {!hunks ? (
                          <div className="muted" style={{ padding: '6px 12px' }}>Loading hunks...</div>
                        ) : hunks.hunks.length === 0 ? (
                          <div className="muted" style={{ padding: '6px 12px' }}>No text changes</div>
                        ) : (
                          hunks.hunks.map((hunk, hIdx) => (
                            <div key={hIdx} className="hunk-card">
                              <div className="hunk-card-header">
                                <span className="grow">{hunk.header}</span>
                                <button
                                  className="toolbar-btn"
                                  onClick={() => handleUnstageHunk(f, hunk)}
                                  title="Unstage this hunk"
                                >
                                  Unstage Hunk
                                </button>
                              </div>
                              <pre className="hunk-lines">
                                {hunk.lines.map((l, lIdx) => (
                                  <div
                                    key={lIdx}
                                    className={`hunk-line ${l.startsWith('+') ? 'added' : l.startsWith('-') ? 'removed' : ''}`}
                                  >
                                    {l}
                                  </div>
                                ))}
                              </pre>
                            </div>
                          ))
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}

          {/* 3. Unstaged Changes */}
          {unstaged.length > 0 && (
            <div className="changes-group">
              <div className="changes-group-header">
                <span className="grow">Changes</span>
                <span className="count-badge">{unstaged.length}</span>
                {selectedUnstagedPaths.size > 1 ? (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <button
                      className="toolbar-btn primary"
                      onClick={() => handleStageSelected(false)}
                      style={{ fontSize: 'var(--font-size-xs)', height: 20, padding: '1px 6px' }}
                      title="Stage selected files"
                    >
                      <Icon name="add" size={10} />
                      <span>Stage ({selectedUnstagedPaths.size})</span>
                    </button>
                    <button
                      className="toolbar-btn text-only"
                      onClick={() => handleStashSelected(false)}
                      style={{ fontSize: 'var(--font-size-xs)', height: 20, padding: '1px 6px', color: 'var(--accent)' }}
                      title="Stash selected files"
                    >
                      <Icon name="git-stash" size={10} />
                      <span>Stash ({selectedUnstagedPaths.size})</span>
                    </button>
                    <button
                      className="toolbar-btn text-only"
                      onClick={() => handleDiscardSelected(false)}
                      style={{ fontSize: 'var(--font-size-xs)', height: 20, padding: '1px 6px', color: 'var(--danger)' }}
                      title="Discard selected files"
                    >
                      <span>Discard ({selectedUnstagedPaths.size})</span>
                    </button>
                  </div>
                ) : (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                    <button
                      className="row-btn"
                      onClick={() => handleStashSelected(false)}
                      title="Stash changes"
                      style={{ fontSize: 'var(--font-size-xs)', padding: '0 4px', display: 'flex', alignItems: 'center', gap: 2 }}
                    >
                      <Icon name="git-stash" size={11} />
                      <span>Stash</span>
                    </button>
                    <button
                      className="row-btn icon-only"
                      onClick={handleStageAll}
                      title="Stage all"
                    >
                      <Icon name="add" size={12} />
                    </button>
                  </div>
                )}
              </div>

              {unstaged.map((f, idx) => {
                const isSelected = selectedFile?.file.path === f.path && selectedFile.source.kind === 'unstaged';
                const isMultiSelected = selectedUnstagedPaths.has(f.path);
                const key = `unstaged:${f.path}`;
                const isFolded = key in openHunks;
                const hunks = openHunks[key];

                return (
                  <div key={`unstaged-${f.path}`} className="change-item-block">
                    <div
                      className={`change-file-row ${isSelected ? 'selected' : ''}`}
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
                            label: isTargetInMulti ? `Discard ${pathsToActOn.length} Selected Files…` : 'Discard Changes…',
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
                            run: () => backend.copy(pathsToActOn.join('\n')),
                          },
                        ]);
                      }}
                      style={{
                        background: isSelected
                          ? 'var(--bg-selected)'
                          : isMultiSelected
                          ? 'rgba(56, 139, 253, 0.25)'
                          : undefined,
                      }}
                    >
                      <span
                        className="fold-icon"
                        onClick={(e) => toggleHunks(f, false, e)}
                        title={isFolded ? 'Fold hunks' : 'Unfold hunks'}
                      >
                        <Icon name={isFolded ? 'chevron-down' : 'chevron-right'} size={11} />
                      </span>
                      <span className={`status-pill status-${f.status}`}>{f.status}</span>
                      <span className="file-path mono grow" title={f.path}>
                        {f.path}
                      </span>
                      <div className="row-actions">
                        <button
                          className="row-btn"
                          onClick={(e) => handleStageFile(f, e)}
                          title="Stage this file"
                        >
                          <Icon name="add" size={12} />
                        </button>
                        <button
                          className="row-btn danger"
                          onClick={(e) => handleDiscardFile(f, e)}
                          title="Discard changes"
                        >
                          <Icon name="close" size={12} />
                        </button>
                      </div>
                    </div>

                    {/* Unfolded Hunk List */}
                    {isFolded && (
                      <div className="unfolded-hunks mono">
                        {!hunks ? (
                          <div className="muted" style={{ padding: '6px 12px' }}>Loading hunks...</div>
                        ) : hunks.hunks.length === 0 ? (
                          <div className="muted" style={{ padding: '6px 12px' }}>No text changes</div>
                        ) : (
                          hunks.hunks.map((hunk, hIdx) => (
                            <div key={hIdx} className="hunk-card">
                              <div className="hunk-card-header">
                                <span className="grow">{hunk.header}</span>
                                <button
                                  className="toolbar-btn primary"
                                  onClick={() => handleStageHunk(f, hunk)}
                                  title="Stage this hunk"
                                >
                                  Stage Hunk
                                </button>
                                <button
                                  className="toolbar-btn danger"
                                  onClick={() => handleDiscardHunk(f, hunk)}
                                  title="Discard this hunk"
                                >
                                  Discard
                                </button>
                              </div>
                              <pre className="hunk-lines">
                                {hunk.lines.map((l, lIdx) => (
                                  <div
                                    key={lIdx}
                                    className={`hunk-line ${l.startsWith('+') ? 'added' : l.startsWith('-') ? 'removed' : ''}`}
                                  >
                                    {l}
                                  </div>
                                ))}
                              </pre>
                            </div>
                          ))
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}

          {/* 4. Untracked Files */}
          {untracked.length > 0 && (
            <div className="changes-group">
              <div className="changes-group-header">
                <span className="grow">Untracked Files</span>
                <span className="count-badge">{untracked.length}</span>
                {selectedUntrackedPaths.size > 1 ? (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <button
                      className="toolbar-btn primary"
                      onClick={() => handleStageSelected(true)}
                      style={{ fontSize: 'var(--font-size-xs)', height: 20, padding: '1px 6px' }}
                      title="Stage selected untracked files"
                    >
                      <Icon name="add" size={10} />
                      <span>Stage ({selectedUntrackedPaths.size})</span>
                    </button>
                    <button
                      className="toolbar-btn text-only"
                      onClick={() => handleDiscardSelected(true)}
                      style={{ fontSize: 'var(--font-size-xs)', height: 20, padding: '1px 6px', color: 'var(--danger)' }}
                      title="Delete selected untracked files"
                    >
                      <span>Discard ({selectedUntrackedPaths.size})</span>
                    </button>
                  </div>
                ) : (
                  <button
                    className="row-btn icon-only"
                    onClick={() => backend.stage(untracked.map((u) => u.path)).then(onRefresh)}
                    title="Stage all untracked files"
                  >
                    <Icon name="add" size={12} />
                  </button>
                )}
              </div>

              {untracked.map((f, idx) => {
                const isSelected = selectedFile?.file.path === f.path;
                const isMultiSelected = selectedUntrackedPaths.has(f.path);
                return (
                  <div
                    key={`untracked-${f.path}`}
                    className={`change-file-row ${isSelected ? 'selected' : ''}`}
                    onClick={(e) => handleUntrackedClick(f, idx, e)}
                    onContextMenu={(e) => {
                      e.stopPropagation();
                      const isTargetInMulti = selectedUntrackedPaths.has(f.path) && selectedUntrackedPaths.size > 1;
                      const pathsToActOn = isTargetInMulti ? Array.from(selectedUntrackedPaths) : [f.path];
                      openMenu(e, [
                        {
                          label: isTargetInMulti ? `Stage ${pathsToActOn.length} Untracked Files` : 'Stage File',
                          run: async () => {
                            await backend.stage(pathsToActOn);
                            setSelectedUntrackedPaths(new Set());
                            onRefresh();
                          },
                        },
                        {
                          label: isTargetInMulti ? `Delete ${pathsToActOn.length} Untracked Files…` : 'Delete File…',
                          run: async () => {
                            if (confirm(`Delete ${pathsToActOn.length} untracked file${pathsToActOn.length > 1 ? 's' : ''}? This cannot be undone.`)) {
                              await backend.discard(pathsToActOn);
                              setSelectedUntrackedPaths(new Set());
                              onRefresh();
                            }
                          },
                        },
                        {
                          label: 'Copy Path',
                          run: () => backend.copy(pathsToActOn.join('\n')),
                        },
                      ]);
                    }}
                    style={{
                      background: isSelected
                        ? 'var(--bg-selected)'
                        : isMultiSelected
                        ? 'rgba(56, 139, 253, 0.25)'
                        : undefined,
                    }}
                  >
                    <span className="status-pill status-?">?</span>
                    <span className="file-path mono grow" title={f.path}>
                      {f.path}
                    </span>
                    <div className="row-actions">
                      <button
                        className="row-btn"
                        onClick={(e) => handleStageFile(f, e)}
                        title="Stage untracked file"
                      >
                        <Icon name="add" size={12} />
                      </button>
                      <button
                        className="row-btn danger"
                        onClick={(e) => handleDiscardFile(f, e)}
                        title="Delete untracked file"
                      >
                        <Icon name="close" size={12} />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* Commit Box at Bottom */}
        <div className="commit-box-container">
          <textarea
            className="commit-textarea"
            rows={3}
            placeholder={`Commit message (Ctrl+Enter to commit on ${state.branch ?? 'detached HEAD'})`}
            value={commitMessage}
            onChange={(e) => setCommitMessage(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
                e.preventDefault();
                handleCommit();
              }
            }}
          />

          <div className="commit-box-controls">
            <label className="checkbox-label" title="Amend the previous commit">
              <input
                type="checkbox"
                checked={amend}
                disabled={!state.head}
                onChange={(e) => setAmend(e.target.checked)}
              />
              <span>Amend</span>
              {state.head && onOpenCommitDetail && (
                <span
                  className="mono muted"
                  style={{ cursor: 'pointer', textDecoration: 'underline', fontSize: 'var(--font-size-xs)' }}
                  onClick={(e) => {
                    e.stopPropagation();
                    if (state.head) onOpenCommitDetail(state.head);
                  }}
                  title="View previous commit detail"
                >
                  ({state.head.slice(0, 7)})
                </span>
              )}
            </label>

            <button
              className="toolbar-btn primary"
              disabled={committing || (!amend && (!commitMessage.trim() || staged.length === 0))}
              onClick={handleCommit}
              style={{ padding: '6px 16px', fontWeight: 600 }}
            >
              <Icon name="check" size={13} />
              <span>{amend ? 'Amend Commit' : `Commit (${staged.length} staged)`}</span>
            </button>
          </div>

          {state.identity?.name && (
            <div className="identity-tag" title="Commit author">
              <Icon name="account" size={12} />
              <span>
                {state.identity.name} &lt;{state.identity.email}&gt;
              </span>
            </div>
          )}
        </div>
      </div>

      {/* Right panel: Diff Viewer for selected file */}
      <div className="changes-diff-panel">
        {loadingDiff ? (
          <div className="empty" style={{ height: '100%' }}>
            <Icon name="loading" spin size={28} />
            <div>Loading diff...</div>
          </div>
        ) : selectedFile ? (
          <DiffViewer
            diffText={diffText}
            file={selectedFile.file}
            source={selectedFile.source}
            onClose={() => setSelectedFile(null)}
            onStage={
              selectedFile.source.kind === 'unstaged'
                ? () => handleStageFile(selectedFile.file)
                : undefined
            }
            onUnstage={
              selectedFile.source.kind === 'staged'
                ? () => handleUnstageFile(selectedFile.file)
                : undefined
            }
            onDiscard={() => handleDiscardFile(selectedFile.file)}
          />
        ) : (
          <div className="empty" style={{ height: '100%' }}>
            <Icon name="file" size={36} />
            <h3 style={{ margin: '10px 0 4px 0' }}>No File Selected</h3>
            <p className="muted" style={{ margin: 0, fontSize: 'var(--font-size-sm)' }}>
              Select a modified or staged file on the left to inspect its diff.
            </p>
          </div>
        )}
      </div>
    </div>
  );
}

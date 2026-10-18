import { useEffect, useMemo, useRef, useState } from 'react';
import type { Action, RepoState, Row } from '../../shared/protocol';
import { WORKTREE } from '../../shared/protocol';
import { LANE_WIDTH, laneCount } from '../../shared/graph';
import { fullDate, getLaneColor, relativeTime, shortHash } from '../../utils/format';
import { backend } from '../../tauri-bridge';
import { Icon } from '../Shared/Icon';
import { GraphCell } from './GraphCell';
import { FilterBar } from './FilterBar';
import { useMenu } from '../Shared/ContextMenu';
import { CustomSelect } from '../Shared/CustomSelect';
import { commitMenu, branchMenu, remoteBranchMenu, tagMenu, dropMenu, selectionMenu, cherryPickMany } from '../../utils/menus';
import { startDrag, dragging, endDrag } from '../../utils/drag';
import { InteractiveCherryPickModal, type CherryPickCandidate } from '../Commit/InteractiveCherryPickModal';

interface GraphViewProps {
  state: RepoState;
  selectedHash?: string | null;
  onSelectCommit: (hash: string) => void;
  onOpenCommitDetail: (hash: string) => void;
  onOpenChanges?: () => void;
  onLoadMore: () => void;
  onAction?: (action: Action) => void;
}

export function GraphView({
  state,
  selectedHash,
  onSelectCommit,
  onOpenCommitDetail,
  onOpenChanges,
  onLoadMore,
  onAction,
}: GraphViewProps) {
  const [copiedHash, setCopiedHash] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState('');
  const [searchMode, setSearchMode] = useState<'all' | 'message' | 'author' | 'hash'>('all');
  const [selectedHashes, setSelectedHashes] = useState<Set<string>>(
    () => new Set(selectedHash ? [selectedHash] : [])
  );
  const [lastClickedIndex, setLastClickedIndex] = useState<number | null>(null);
  const [interactiveCherryPickCommits, setInteractiveCherryPickCommits] = useState<CherryPickCandidate[] | null>(null);
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const openMenu = useMenu();

  useEffect(() => {
    if (selectedHash) {
      setSelectedHashes((prev) => {
        if (prev.has(selectedHash) && prev.size > 1) return prev;
        return new Set([selectedHash]);
      });
    } else {
      setSelectedHashes(new Set());
    }
  }, [selectedHash]);

  // Scroll to selected commit row when selectedHash changes
  useEffect(() => {
    if (!selectedHash || selectedHash === WORKTREE || !scrollContainerRef.current) return;
    const targetEl = scrollContainerRef.current.querySelector<HTMLElement>(`[data-hash="${selectedHash}"]`);
    if (targetEl) {
      targetEl.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    }
  }, [selectedHash]);

  // Press Escape to clear multi-selection
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && selectedHashes.size > 1) {
        if (selectedHash) {
          setSelectedHashes(new Set([selectedHash]));
        } else {
          setSelectedHashes(new Set());
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [selectedHashes, selectedHash]);

  const handleRowClick = (row: Row, index: number, e: React.MouseEvent) => {
    if (row.hash === WORKTREE) {
      if (onOpenChanges) onOpenChanges();
      setSelectedHashes(new Set([WORKTREE]));
      setLastClickedIndex(index);
      onSelectCommit(WORKTREE);
      return;
    }

    if (e.ctrlKey || e.metaKey) {
      // Toggle commit in selection
      const next = new Set(selectedHashes);
      if (next.has(row.hash)) {
        next.delete(row.hash);
        if (next.size === 0) {
          onSelectCommit('');
        } else {
          const remaining = Array.from(next);
          onSelectCommit(remaining[remaining.length - 1]);
        }
      } else {
        next.add(row.hash);
        onSelectCommit(row.hash);
      }
      setSelectedHashes(next);
      setLastClickedIndex(index);
    } else if (e.shiftKey && lastClickedIndex !== null) {
      // Range selection
      const start = Math.min(lastClickedIndex, index);
      const end = Math.max(lastClickedIndex, index);
      const next = new Set(selectedHashes);
      for (let i = start; i <= end; i++) {
        const r = state.rows[i];
        if (r && r.hash !== WORKTREE) {
          next.add(r.hash);
        }
      }
      setSelectedHashes(next);
      onSelectCommit(row.hash);
    } else {
      // Single commit selection
      setSelectedHashes(new Set([row.hash]));
      setLastClickedIndex(index);
      onSelectCommit(row.hash);
    }
  };

  const handleEditMessage = async (row: Row) => {
    const newMsg = window.prompt(`Edit commit message for ${shortHash(row.hash)}:`, row.subject);
    if (!newMsg || !newMsg.trim() || newMsg.trim() === row.subject) return;
    try {
      await backend.rewordCommit(row.hash, newMsg.trim());
      await backend.refresh();
    } catch (err) {
      alert(`Could not reword commit: ${err}`);
    }
  };

  // Highlight matches among loaded commits
  const matchingHashes = useMemo(() => {
    if (!searchQuery.trim()) return null;
    const q = searchQuery.trim().toLowerCase();
    const set = new Set<string>();
    for (const r of state.rows) {
      if (searchMode === 'all') {
        if (
          r.subject.toLowerCase().includes(q) ||
          r.author.toLowerCase().includes(q) ||
          r.hash.toLowerCase().startsWith(q)
        ) {
          set.add(r.hash);
        }
      } else if (searchMode === 'message') {
        if (r.subject.toLowerCase().includes(q)) set.add(r.hash);
      } else if (searchMode === 'author') {
        if (r.author.toLowerCase().includes(q)) set.add(r.hash);
      } else if (searchMode === 'hash') {
        if (r.hash.toLowerCase().startsWith(q)) set.add(r.hash);
      }
    }
    return set;
  }, [searchQuery, searchMode, state.rows]);

  const handleSearchSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!searchQuery.trim()) {
      backend.setFilter(null);
      return;
    }
    if (searchMode === 'message') {
      backend.setFilter({ kind: 'message', query: searchQuery.trim() });
    } else if (searchMode === 'author') {
      backend.setFilter({ kind: 'author', query: searchQuery.trim() });
    } else if (searchMode === 'hash') {
      backend.setFilter({ kind: 'ref', ref: searchQuery.trim() });
    }
  };

  // Compute maximum lane count across visible rows to size the graph column correctly
  let maxLanes = 1;
  for (const row of state.rows) {
    maxLanes = Math.max(maxLanes, laneCount(row.graph));
  }
  const graphWidth = Math.max(LANE_WIDTH * 2, maxLanes * LANE_WIDTH + 8);
  const rowHeight = 28;

  // Build a lookup of refs pointing to each commit hash
  const branchMap = new Map<string, Array<{ name: string; current: boolean }>>();
  for (const b of state.branches) {
    const list = branchMap.get(b.hash) ?? [];
    list.push({ name: b.name, current: b.current });
    branchMap.set(b.hash, list);
  }

  const remoteBranchMap = new Map<string, string[]>();
  for (const rb of state.remoteBranches) {
    const list = remoteBranchMap.get(rb.hash) ?? [];
    list.push(rb.name);
    remoteBranchMap.set(rb.hash, list);
  }

  const tagMap = new Map<string, string[]>();
  for (const t of state.tags) {
    const list = tagMap.get(t.hash) ?? [];
    list.push(t.name);
    tagMap.set(t.hash, list);
  }

  const handleCopyHash = async (hash: string, e: React.MouseEvent) => {
    e.stopPropagation();
    await backend.copy(hash);
    setCopiedHash(hash);
    setTimeout(() => setCopiedHash(null), 2000);
  };

  if (state.rows.length === 0) {
    return (
      <div className="empty">
        <Icon name="git-commit" size={32} />
        <div>No commits in this repository.</div>
      </div>
    );
  }

  const handleScroll = (e: React.UIEvent<HTMLDivElement>) => {
    const el = e.currentTarget;
    if (state.hasMore && el.scrollTop + el.clientHeight >= el.scrollHeight - 180) {
      onLoadMore();
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%', overflow: 'hidden', position: 'relative' }}>
      {/* 1. Graph Filter & Search Toolbar */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: '6px 12px',
          background: 'var(--bg-secondary)',
          borderBottom: '1px solid var(--border)',
          gap: 12,
        }}
      >
        {/* Left Status: Commits & Active Branch */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span style={{ fontSize: 'var(--font-size-sm)', fontWeight: 600, color: 'var(--text-primary)', display: 'flex', alignItems: 'center', gap: 6 }}>
            <Icon name="git-commit" size={14} style={{ color: 'var(--accent)' }} />
            <span>Commits</span>
          </span>
          {state.branch && (
            <span
              className="branch-badge current"
              style={{
                fontSize: 'var(--font-size-xs)',
                padding: '2px 8px',
                borderRadius: 10,
                background: 'rgba(56, 139, 253, 0.15)',
                color: 'var(--accent)',
                fontWeight: 600,
                display: 'flex',
                alignItems: 'center',
                gap: 4,
              }}
              title={`Current active branch: ${state.branch}`}
            >
              <Icon name="check" size={11} />
              <span>{state.branch}</span>
            </span>
          )}
          <span style={{ fontSize: 'var(--font-size-xs)', color: 'var(--text-muted)' }}>
            ({state.rows.length}{state.hasMore ? '+' : ''} commits)
          </span>
        </div>

        {/* Search Bar */}
        <form
          onSubmit={handleSearchSubmit}
          style={{ display: 'flex', alignItems: 'center', gap: 6 }}
        >
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              background: 'var(--bg-primary)',
              border: '1px solid var(--border)',
              borderRadius: 3,
              padding: '2px 8px',
              gap: 6,
            }}
          >
            <Icon name="search" size={13} />
            <input
              type="text"
              placeholder={
                searchMode === 'all'
                  ? 'Search commits...'
                  : `Search by ${searchMode}...`
              }
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              style={{
                border: 'none',
                background: 'transparent',
                outline: 'none',
                fontSize: 'var(--font-size-sm)',
                width: 180,
                color: 'var(--text-primary)',
              }}
            />
            {searchQuery && (
              <span
                style={{ cursor: 'pointer', display: 'flex', alignItems: 'center' }}
                onClick={() => setSearchQuery('')}
                title="Clear search"
              >
                <Icon name="close" size={12} />
              </span>
            )}
          </div>

          <CustomSelect
            value={searchMode}
            onChange={(val) => setSearchMode(val as any)}
            compact
            options={[
              { value: 'all', label: 'Loaded' },
              { value: 'message', label: 'Message' },
              { value: 'author', label: 'Author' },
              { value: 'hash', label: 'Hash' },
            ]}
            style={{ minWidth: 90 }}
          />

          {matchingHashes && (
            <span
              className="count-badge"
              style={{
                background: matchingHashes.size > 0 ? 'var(--accent)' : 'var(--bg-tertiary)',
                color: matchingHashes.size > 0 ? '#fff' : 'var(--text-muted)',
              }}
            >
              {matchingHashes.size} {matchingHashes.size === 1 ? 'match' : 'matches'}
            </span>
          )}
        </form>
      </div>

      {/* FilterBar if filter/scope active */}
      <FilterBar state={state} />

      {/* 2. Scrollable Commit Table */}
      <div ref={scrollContainerRef} className="graph-container" onScroll={handleScroll} style={{ flex: 1, overflowY: 'auto' }}>
        <div className="commit-table">
          {/* Uncommitted changes top row */}
          {state.changes > 0 && (!state.rows[0] || state.rows[0].hash !== WORKTREE) && (
            <div
              className="commit-row worktree-row"
              data-hash={WORKTREE}
              onClick={onOpenChanges}
              onDoubleClick={onOpenChanges}
              style={{
                cursor: 'pointer',
                background: 'rgba(56, 139, 253, 0.08)',
                borderBottom: '1px dashed var(--border)',
              }}
              title="Click to view and stage uncommitted changes"
            >
              <div
                className="commit-graph-cell"
                style={{ width: graphWidth, minWidth: graphWidth }}
              >
                <svg width={graphWidth} height={rowHeight}>
                  <circle
                    cx={LANE_WIDTH / 2}
                    cy={rowHeight / 2}
                    r={5}
                    fill="none"
                    stroke="var(--accent)"
                    strokeWidth={2}
                  />
                  <line
                    x1={LANE_WIDTH / 2}
                    y1={rowHeight / 2 + 5}
                    x2={LANE_WIDTH / 2}
                    y2={rowHeight}
                    stroke="var(--accent)"
                    strokeWidth={2}
                    strokeDasharray="3 3"
                  />
                </svg>
              </div>

              <div className="commit-message-cell">
                <span className="count-badge" style={{ background: 'var(--accent)', color: '#fff', marginRight: 6 }}>
                  {state.changes}
                </span>
                <span className="grow" style={{ fontWeight: 600, color: 'var(--accent)' }}>
                  // WIP: {state.changes} uncommitted changes
                </span>
              </div>

              <div className="commit-meta-cell">
                <span className="muted">Working Tree</span>
              </div>
            </div>
          )}

          {state.rows.map((row: Row, index: number) => {
            const isWorktree = row.hash === WORKTREE;
            const isSelected = selectedHashes.has(row.hash) || selectedHash === row.hash;
            const isMatched = matchingHashes ? matchingHashes.has(row.hash) : false;
            const branches = branchMap.get(row.hash) ?? [];
            const remoteBranches = remoteBranchMap.get(row.hash) ?? [];
            const tags = tagMap.get(row.hash) ?? [];

            return (
              <div
                key={row.hash}
                data-hash={row.hash}
                className={`commit-row ${isSelected ? 'selected' : ''} ${isMatched ? 'search-match' : ''}`}
                style={{
                  background: isMatched && !isSelected ? 'rgba(255, 200, 0, 0.12)' : undefined,
                  borderLeft: isMatched ? '3px solid #ffcc00' : undefined,
                }}
              onClick={(e) => handleRowClick(row, index, e)}
              onDoubleClick={() => {
                if (isWorktree && onOpenChanges) {
                  onOpenChanges();
                } else if (!isWorktree) {
                  onOpenCommitDetail(row.hash);
                }
              }}
              onContextMenu={(e) => {
                if (selectedHashes.has(row.hash) && selectedHashes.size > 1) {
                  const selectedRows = state.rows.filter((r) => selectedHashes.has(r.hash));
                  openMenu(
                    e,
                    selectionMenu(
                      selectedRows,
                      state,
                      (c) => {
                        backend.openCompare(
                          { name: c.fromName, hash: c.from },
                          { name: c.toName, hash: c.to }
                        );
                      },
                      (rows) => {
                        setInteractiveCherryPickCommits([...rows].reverse());
                      }
                    )
                  );
                } else {
                  setSelectedHashes(new Set([row.hash]));
                  setLastClickedIndex(index);
                  onSelectCommit(row.hash);
                  openMenu(
                    e,
                    commitMenu(row, state, {
                      selected: row.hash,
                      onInteractiveRebase: () => {},
                      onCompare: (c) => {
                        backend.openCompare(
                          { name: c.fromName, hash: c.from },
                          { name: c.toName, hash: c.to }
                        );
                      },
                      onEditMessage: () => handleEditMessage(row),
                      onInteractiveCherryPick: () => setInteractiveCherryPickCommits([row]),
                    })
                  );
                }
              }}
              draggable={!isWorktree}
              onDragStart={(e) => {
                startDrag(e, {
                  kind: 'commit',
                  hash: row.hash,
                  isMerge: row.parents.length > 1,
                });
              }}
              onDragEnd={endDrag}
              onDragOver={(e) => {
                if (dragging()) e.preventDefault();
              }}
              onDrop={(e) => {
                const src = dragging();
                if (src) {
                  const entries = dropMenu(src, row, state);
                  if (entries.length) {
                    openMenu(e, entries);
                  }
                }
                endDrag();
              }}
            >
              {/* 1. Graph Column */}
              <div
                className="commit-graph-cell"
                style={{ width: graphWidth, minWidth: graphWidth }}
              >
                <GraphCell
                  graph={row.graph}
                  width={graphWidth}
                  height={rowHeight}
                  lane={LANE_WIDTH}
                  hollow={isWorktree}
                />
              </div>

              {/* 2. Message Column */}
              <div className="commit-message-cell">
                {/* Branch / Tag Badges */}
                {branches.map((b) => (
                  <span
                    key={`b-${b.name}`}
                    className={`ref-tag branch ${b.current ? 'current' : ''}`}
                    style={{ '--lane': getLaneColor(row.graph.color) } as React.CSSProperties}
                    title={b.current ? `Current branch: ${b.name}` : `Double-click to checkout branch: ${b.name}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onSelectCommit(row.hash);
                    }}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      if (!b.current) {
                        const act: Action = { kind: 'checkout', target: 'branch', ref: b.name };
                        if (onAction) onAction(act);
                        else backend.action(act);
                      }
                    }}
                    onContextMenu={(e) => {
                      e.stopPropagation();
                      openMenu(
                        e,
                        branchMenu(
                          { name: b.name, hash: row.hash, current: b.current },
                          state,
                          (c) => backend.openCompare({ name: c.fromName, hash: c.from }, { name: c.toName, hash: c.to })
                        )
                      );
                    }}
                  >
                    <Icon name="git-branch" size={11} />
                    <span>{b.name}</span>
                  </span>
                ))}

                {remoteBranches.map((rb) => (
                  <span
                    key={`rb-${rb}`}
                    className="ref-tag remote"
                    style={{ '--lane': getLaneColor(row.graph.color) } as React.CSSProperties}
                    title={`Double-click to checkout remote branch: ${rb}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onSelectCommit(row.hash);
                    }}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      const act: Action = { kind: 'checkout', target: 'remote', ref: rb };
                      if (onAction) onAction(act);
                      else backend.action(act);
                    }}
                    onContextMenu={(e) => {
                      e.stopPropagation();
                      openMenu(
                        e,
                        remoteBranchMenu(
                          { name: rb, hash: row.hash },
                          state,
                          (c) => backend.openCompare({ name: c.fromName, hash: c.from }, { name: c.toName, hash: c.to })
                        )
                      );
                    }}
                  >
                    <Icon name="repo-pull" size={11} />
                    <span>{rb}</span>
                  </span>
                ))}

                {tags.map((t) => (
                  <span
                    key={`t-${t}`}
                    className="ref-tag tag"
                    title={`Double-click to checkout tag: ${t}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      onSelectCommit(row.hash);
                    }}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      const act: Action = { kind: 'checkout', target: 'detached', ref: t };
                      if (onAction) onAction(act);
                      else backend.action(act);
                    }}
                    onContextMenu={(e) => {
                      e.stopPropagation();
                      openMenu(
                        e,
                        tagMenu(
                          { name: t, hash: row.hash },
                          state,
                          (c) => backend.openCompare({ name: c.fromName, hash: c.from }, { name: c.toName, hash: c.to })
                        )
                      );
                    }}
                  >
                    <Icon name="star-full" size={11} />
                    <span>{t}</span>
                  </span>
                ))}

                {/* Subject / Title */}
                <span className="grow" title={row.subject}>
                  {isWorktree ? <em>{row.subject}</em> : row.subject}
                </span>
              </div>

              {/* 3. Metadata Column */}
              <div className="commit-meta-cell">
                {!isWorktree && (
                  <>
                    <span title={row.email ? `${row.author} <${row.email}>` : row.author}>
                      {row.author}
                    </span>
                    <span title={fullDate(row.date)}>{relativeTime(row.date)}</span>
                    <span
                      className="mono"
                      style={{ cursor: 'pointer', textDecoration: 'underline dotted' }}
                      onClick={(e) => handleCopyHash(row.hash, e)}
                      title="Click to copy full commit hash"
                    >
                      {copiedHash === row.hash ? 'copied!' : shortHash(row.hash)}
                    </span>
                  </>
                )}
                {isWorktree && <span className="muted">Working Tree</span>}
              </div>
            </div>
          );
        })}
      </div>

      {/* Load More Button */}
      {state.hasMore && (
        <div style={{ padding: '16px 12px', textAlign: 'center', background: 'var(--bg-secondary)', borderTop: '1px solid var(--border-subtle)' }}>
          <button className="toolbar-btn primary" onClick={onLoadMore} style={{ padding: '6px 20px', fontSize: 'var(--font-size-sm)', gap: 8, margin: '0 auto' }}>
            <Icon name="arrow-down" size={14} />
            <span>Load older commits ({state.rows.length} loaded)</span>
          </button>
        </div>
      )}
      </div>

      {/* Floating Multi-Selection Action Bar */}
      {selectedHashes.size > 1 && (
        <div className="multi-select-bar">
          <div className="multi-select-info">
            <Icon name="check-all" size={14} />
            <span>
              <strong>{selectedHashes.size}</strong> commits selected
            </span>
          </div>
          <div className="multi-select-actions">
            <button
              className="toolbar-btn primary"
              onClick={() => {
                const selectedRows = state.rows.filter((r) => selectedHashes.has(r.hash));
                setInteractiveCherryPickCommits([...selectedRows].reverse());
              }}
              title={`Interactive cherry-pick ${selectedHashes.size} commits with reword/drop support`}
              style={{ background: '#e5a13a', color: '#1e1e1e', fontWeight: 600 }}
            >
              <Icon name="repo-clone" size={13} />
              <span>Interactive Cherry-pick ({selectedHashes.size})…</span>
            </button>

            <button
              className="toolbar-btn"
              onClick={() => {
                const selectedRows = state.rows.filter((r) => selectedHashes.has(r.hash));
                cherryPickMany(selectedRows, state);
              }}
              title={`Direct cherry-pick ${selectedHashes.size} commits onto ${state.branch ?? 'HEAD'}`}
            >
              <span>Direct Cherry-pick</span>
            </button>

            {selectedHashes.size === 2 && (
              <button
                className="toolbar-btn"
                onClick={() => {
                  const selectedRows = state.rows.filter((r) => selectedHashes.has(r.hash));
                  const newest = selectedRows[0];
                  const oldest = selectedRows[1];
                  backend.openCompare(
                    { name: shortHash(oldest.hash), hash: oldest.hash },
                    { name: shortHash(newest.hash), hash: newest.hash }
                  );
                }}
                title="Compare the two selected commits"
              >
                <Icon name="git-compare" size={13} />
                <span>Compare</span>
              </button>
            )}

            <button
              className="toolbar-btn"
              onClick={async () => {
                const hashes = state.rows
                  .filter((r) => selectedHashes.has(r.hash))
                  .map((r) => r.hash)
                  .join('\n');
                await backend.copy(hashes);
              }}
              title="Copy selected hashes to clipboard"
            >
              <Icon name="copy" size={13} />
              <span>Copy hashes</span>
            </button>

            <button
              className="toolbar-btn icon-only"
              onClick={() => {
                if (selectedHash) setSelectedHashes(new Set([selectedHash]));
                else setSelectedHashes(new Set());
              }}
              title="Clear selection (Esc)"
            >
              <Icon name="close" size={13} />
            </button>
          </div>
        </div>
      )}

      {/* Interactive Cherry Pick Modal */}
      {interactiveCherryPickCommits && (
        <InteractiveCherryPickModal
          commits={interactiveCherryPickCommits}
          targetBranch={state.branch ?? 'HEAD'}
          targetHash={state.head ?? undefined}
          repoName={state.root.split('/').pop()}
          onClose={() => setInteractiveCherryPickCommits(null)}
          onSuccess={() => {
            setSelectedHashes(new Set());
            backend.refresh();
          }}
        />
      )}
    </div>
  );
}

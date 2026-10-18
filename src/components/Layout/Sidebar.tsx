import { useState } from 'react';
import type { Action, RepoState } from '../../shared/protocol';
import { getLaneColor, relativeTime, shortHash } from '../../utils/format';
import { Icon } from '../Shared/Icon';
import { useMenu } from '../Shared/ContextMenu';
import { branchMenu, remoteBranchMenu, tagMenu, stashMenu, worktreeMenu } from '../../utils/menus';
import { startDrag, endDrag } from '../../utils/drag';
import { backend } from '../../tauri-bridge';

interface SidebarProps {
  state: RepoState | null;
  onAction: (action: Action) => void;
  onSelectCommit: (hash: string) => void;
  selectedCommit?: string | null;
  onSelectRepo?: (root: string) => void;
  width?: number;
}

export function Sidebar({
  state,
  onAction,
  onSelectCommit,
  selectedCommit,
  onSelectRepo,
  width,
}: SidebarProps) {
  const [branchesOpen, setBranchesOpen] = useState(true);
  const [remotesOpen, setRemotesOpen] = useState(false);
  const [tagsOpen, setTagsOpen] = useState(false);
  const [submodulesOpen, setSubmodulesOpen] = useState(true);
  const [stashesOpen, setStashesOpen] = useState(false);
  const [worktreesOpen, setWorktreesOpen] = useState(false);
  const openMenu = useMenu();

  if (!state) {
    return (
      <aside className="sidebar" style={{ width: width ? `${width}px` : undefined }}>
        <div style={{ padding: 16, color: 'var(--text-muted)' }}>
          No repository selected.
        </div>
      </aside>
    );
  }

  return (
    <aside className="sidebar" style={{ width: width ? `${width}px` : undefined }}>
      {/* 1. Local Branches */}
      <div className="sidebar-section">
        <div
          className="sidebar-header"
          onClick={() => setBranchesOpen(!branchesOpen)}
        >
          <div className="title">
            <Icon
              name={branchesOpen ? 'chevron-down' : 'chevron-right'}
              size={12}
            />
            <span>Branches</span>
          </div>
          <span className="count-badge">{state.branches.length}</span>
        </div>

        {branchesOpen && (
          <ul className="sidebar-list">
            {state.branches.map((b) => {
              const commitRow = state.rows.find((r) => r.hash === b.hash);
              const branchColor = commitRow ? getLaneColor(commitRow.graph.color) : undefined;
              return (
              <li
                key={b.name}
                className={`sidebar-item ${b.current ? 'active' : ''} ${selectedCommit === b.hash ? 'selected' : ''}`}
                onClick={() => {
                  onSelectCommit(b.hash);
                }}
                onDoubleClick={() => {
                  if (!b.current) {
                    if (state.openBranches === 'worktree') {
                      onAction({ kind: 'openInWorktree', name: b.name });
                    } else {
                      onAction({
                        kind: 'checkout',
                        target: 'branch',
                        ref: b.name,
                      });
                    }
                  }
                }}
                onContextMenu={(e) => {
                  openMenu(
                    e,
                    branchMenu(b, state, (c) =>
                      backend.openCompare(
                        { name: c.fromName, hash: c.from },
                        { name: c.toName, hash: c.to }
                      )
                    )
                  );
                }}
                draggable={true}
                onDragStart={(e) => {
                  startDrag(e, {
                    kind: 'branch',
                    name: b.name,
                    hash: b.hash,
                    local: true,
                    current: b.current,
                  });
                }}
                onDragEnd={endDrag}
                title={
                  b.current
                    ? `Current branch: ${b.name}`
                    : `${b.name} (${shortHash(b.hash)}) - Click to locate in graph, double-click to checkout`
                }
              >
                <Icon
                  name={b.current ? 'check' : 'git-branch'}
                  size={14}
                  style={{
                    color: b.current ? 'var(--accent)' : 'inherit',
                  }}
                />
                {branchColor && (
                  <span
                    className="branch-bullet"
                    style={{ backgroundColor: branchColor }}
                    aria-hidden="true"
                  />
                )}
                <span className="item-label">{b.name}</span>
                {b.upstream && (
                  <span className="item-badge">
                    {b.upstream.ahead ? `↑${b.upstream.ahead} ` : ''}
                    {b.upstream.behind ? `↓${b.upstream.behind}` : ''}
                  </span>
                )}
              </li>
            );
            })}
          </ul>
        )}
      </div>

      {/* 2. Remote Branches */}
      {state.remoteBranches.length > 0 && (
        <div className="sidebar-section">
          <div
            className="sidebar-header"
            onClick={() => setRemotesOpen(!remotesOpen)}
          >
            <div className="title">
              <Icon
                name={remotesOpen ? 'chevron-down' : 'chevron-right'}
                size={12}
              />
              <span>Remote Branches</span>
            </div>
            <span className="count-badge">{state.remoteBranches.length}</span>
          </div>

          {remotesOpen && (
            <ul className="sidebar-list">
              {state.remoteBranches.map((rb) => (
                <li
                  key={rb.name}
                  className={`sidebar-item ${selectedCommit === rb.hash ? 'selected' : ''}`}
                  onClick={() => onSelectCommit(rb.hash)}
                  onDoubleClick={() =>
                    onAction({
                      kind: 'checkout',
                      target: 'remote',
                      ref: rb.name,
                    })
                  }
                  onContextMenu={(e) => {
                    openMenu(
                      e,
                      remoteBranchMenu(rb, state, (c) =>
                        backend.openCompare(
                          { name: c.fromName, hash: c.from },
                          { name: c.toName, hash: c.to }
                        )
                      )
                    );
                  }}
                  draggable={true}
                  onDragStart={(e) => {
                    startDrag(e, {
                      kind: 'branch',
                      name: rb.name,
                      hash: rb.hash,
                      local: false,
                      current: false,
                    });
                  }}
                  onDragEnd={endDrag}
                  title={`${rb.name} (${shortHash(rb.hash)}) - Click to locate in graph, double-click to checkout`}
                >
                  <Icon name="repo-pull" size={14} />
                  <span className="item-label">{rb.name}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      {/* 3. Tags */}
      {state.tags.length > 0 && (
        <div className="sidebar-section">
          <div
            className="sidebar-header"
            onClick={() => setTagsOpen(!tagsOpen)}
          >
            <div className="title">
              <Icon
                name={tagsOpen ? 'chevron-down' : 'chevron-right'}
                size={12}
              />
              <span>Tags</span>
            </div>
            <span className="count-badge">{state.tags.length}</span>
          </div>

          {tagsOpen && (
            <ul className="sidebar-list">
              {state.tags.map((tag) => (
                <li
                  key={tag.name}
                  className={`sidebar-item ${selectedCommit === tag.hash ? 'active' : ''}`}
                  onClick={() => onSelectCommit(tag.hash)}
                  onContextMenu={(e) => {
                    openMenu(
                      e,
                      tagMenu(tag, state, (c) =>
                        backend.openCompare(
                          { name: c.fromName, hash: c.from },
                          { name: c.toName, hash: c.to }
                        )
                      )
                    );
                  }}
                  title={`Go to tag ${tag.name} (${shortHash(tag.hash)})`}
                >
                  <Icon name="star-full" size={14} style={{ color: 'var(--warning)' }} />
                  <span className="item-label">{tag.name}</span>
                  <span className="item-badge mono">{shortHash(tag.hash)}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      {/* 4. Submodules */}
      {state.submodules.length > 0 && (
        <div className="sidebar-section">
          <div
            className="sidebar-header"
            onClick={() => setSubmodulesOpen(!submodulesOpen)}
          >
            <div className="title">
              <Icon
                name={submodulesOpen ? 'chevron-down' : 'chevron-right'}
                size={12}
              />
              <span>Submodules</span>
            </div>
            <span className="count-badge">{state.submodules.length}</span>
          </div>

          {submodulesOpen && (
            <ul className="sidebar-list">
              {state.submodules.map((sub) => {
                const isInitialized = !!sub.head;
                const isSynced = isInitialized && sub.head && sub.recorded && sub.head === sub.recorded;
                const hasDrift = isInitialized && ((sub.ahead && sub.ahead > 0) || (sub.behind && sub.behind > 0));
                return (
                  <li
                    key={sub.path}
                    className="sidebar-item"
                    onClick={() => {
                      const subPath = `${state.root.replace(/[\\/]+$/, '')}/${sub.path}`;
                      if (onSelectRepo) {
                        onSelectRepo(subPath);
                      } else {
                        backend.selectRepo(subPath);
                      }
                    }}
                    onContextMenu={(e) => {
                      const subPath = `${state.root.replace(/[\\/]+$/, '')}/${sub.path}`;
                      openMenu(e, [
                        {
                          label: 'Open in New Window',
                          run: () => {
                            backend.openInNewWindow(subPath).catch((err) => {
                              alert(`Failed to open in new window: ${err}`);
                            });
                          },
                        },
                        {
                          label: 'Switch to Repository',
                          run: () => {
                            if (onSelectRepo) {
                              onSelectRepo(subPath);
                            } else {
                              backend.selectRepo(subPath);
                            }
                          },
                        },
                        {
                          label: 'Update Submodule',
                          run: () => {
                            onAction({ kind: 'submoduleUpdate', path: sub.path } as any);
                          },
                        },
                        {
                          label: 'Update Submodule (Remote)',
                          run: () => {
                            onAction({ kind: 'submoduleUpdate', path: sub.path, remote: true } as any);
                          },
                        },
                        {
                          label: 'Sync Submodule URLs',
                          run: () => {
                            onAction({ kind: 'submoduleSync' } as any);
                          },
                        },
                      ]);
                    }}
                    title={`${sub.path} -> ${sub.url} (${sub.headBranch || (sub.head ? sub.head.slice(0, 7) : 'uninitialized')})`}
                  >
                    <Icon name="file-submodule" size={14} />
                    <span className="item-label mono">{sub.name || sub.path}</span>
                    {isSynced && (
                      <span className="item-badge badge-ok" title="Anchored to recorded commit">
                        <Icon name="check" size={11} />
                        <span>synced</span>
                      </span>
                    )}
                    {hasDrift && (
                      <span className="item-badge badge-drift" title={`${sub.ahead ?? 0} ahead, ${sub.behind ?? 0} behind recorded commit`}>
                        {!!sub.ahead && `+${sub.ahead}`}
                        {!!sub.behind && ` -${sub.behind}`}
                      </span>
                    )}
                    {!isSynced && !hasDrift && (
                      <span
                        className="item-badge mono"
                        style={{
                          color: isInitialized ? 'var(--text-muted)' : 'var(--warning)',
                        }}
                      >
                        {sub.headBranch || (sub.head ? sub.head.slice(0, 7) : 'uninit')}
                      </span>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      )}

      {/* 5. Stashes */}
      <div className="sidebar-section">
        <div
          className="sidebar-header"
          onClick={() => setStashesOpen(!stashesOpen)}
          onContextMenu={(e) => {
            openMenu(e, [
              {
                label: 'Stash all changes…',
                run: async () => {
                  const msg = window.prompt('Stash message (optional):');
                  if (msg === null) return;
                  await backend.stashPush(undefined, false, msg.trim() || undefined);
                  backend.refresh();
                },
              },
              {
                label: 'Stash staged changes…',
                run: async () => {
                  const msg = window.prompt('Stash message (optional):');
                  if (msg === null) return;
                  await backend.stashPush(undefined, true, msg.trim() || undefined);
                  backend.refresh();
                },
              },
            ]);
          }}
        >
          <div className="title">
            <Icon
              name={stashesOpen ? 'chevron-down' : 'chevron-right'}
              size={12}
            />
            <span>Stashes</span>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <span className="count-badge">{state.stashes.length}</span>
            <button
              className="toolbar-btn icon-only text-only"
              onClick={async (e) => {
                e.stopPropagation();
                const msg = window.prompt('Create new stash (optional message):');
                if (msg === null) return;
                await backend.stashPush(undefined, false, msg.trim() || undefined);
                backend.refresh();
              }}
              title="Create new stash from working tree"
              style={{ padding: '0 2px', height: 16 }}
            >
              <Icon name="add" size={11} />
            </button>
          </div>
        </div>

        {stashesOpen && (
          <ul className="sidebar-list">
            {state.stashes.length === 0 ? (
              <li style={{ padding: '6px 20px', color: 'var(--text-muted)', fontSize: 'var(--font-size-xs)' }}>
                No stashes
              </li>
            ) : (
              state.stashes.map((stash) => (
                <li
                  key={stash.ref}
                  className={`sidebar-item ${selectedCommit === stash.hash ? 'active' : ''}`}
                  onClick={() => onSelectCommit(stash.hash)}
                  onContextMenu={(e) => {
                    openMenu(e, stashMenu(stash));
                  }}
                  title={`${stash.ref}: ${stash.message} (${relativeTime(stash.date)})`}
                >
                  <Icon name="git-stash" size={14} />
                  <span className="item-label">{stash.message || stash.ref}</span>
                  <span className="item-badge">{relativeTime(stash.date)}</span>
                </li>
              ))
            )}
          </ul>
        )}
      </div>

      {/* 5. Worktrees */}
      {state.worktrees.length > 0 && (
        <div className="sidebar-section">
          <div
            className="sidebar-header"
            onClick={() => setWorktreesOpen(!worktreesOpen)}
          >
            <div className="title">
              <Icon
                name={worktreesOpen ? 'chevron-down' : 'chevron-right'}
                size={12}
              />
              <span>Worktrees</span>
            </div>
            <span className="count-badge">{state.worktrees.length}</span>
          </div>

          {worktreesOpen && (
            <ul className="sidebar-list">
              {state.worktrees.map((wt) => (
                <li
                  key={wt.path}
                  className={`sidebar-item ${wt.current ? 'active' : ''}`}
                  onContextMenu={(e) => {
                    openMenu(e, worktreeMenu(wt, state));
                  }}
                  title={`${wt.path} (${wt.branch || 'detached'})`}
                >
                  <Icon name="worktree" size={14} />
                  <span className="item-label">
                    {wt.branch || wt.path.split('/').pop()}
                  </span>
                  {wt.current && <span className="item-badge">current</span>}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </aside>
  );
}
